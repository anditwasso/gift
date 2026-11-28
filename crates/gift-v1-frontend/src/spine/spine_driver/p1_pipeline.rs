// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Unified Single-Spine P-1 end-to-end check, build, and VM run driver.

use super::p1_surface_checks::{
    check_p1_linear_conservation_breach, check_p1_surface_semantic_invariants,
};
use super::rust0_quality::{
    enforce_final_rust0_quality_contract, inject_system_spec_summary_header,
    polish_final_rust0_source,
};
use crate::Program;
use crate::spine_stage5_verify::{derive_proof_erasure_metadata, verify_program_spine};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt::Write as _;

// ============================================================================
// Unified Single-Spine P-1 End-to-End Driver (Track 10 — ADR-072 / ADR-073)
// ============================================================================

/// End-to-end report produced by the unified P-1 Single-Spine pipeline (Stages 1 through 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpineP1FullReport {
    pub hir_types: usize,
    pub hir_fns: usize,
    pub hir_units: usize,
    pub mir_stack_bytes: usize,
    pub wall2_tag: String,
    pub rust0_bytes: usize,
    pub vm_steps: u64,
    /// Number of constant expressions folded by the Stage 4 P-1 MIR SCCP pass.
    pub mir_opt_folded_constants: usize,
    /// Number of redundant subexpressions eliminated by the Stage 4 P-1 MIR GVN pass.
    pub mir_opt_gvn_eliminated: usize,
    /// Number of loop-invariant bindings or expressions hoisted by the Stage 4 P-1 MIR LICM pass.
    pub mir_opt_hoisted_invariants: usize,
    /// Number of dead statements removed by the Stage 4 P-1 MIR DCE pass.
    pub mir_opt_dce_removed: usize,
    /// Whether all `match` expressions passed Maranget (2008) static exhaustiveness checking.
    pub maranget_exhaustive: bool,
    /// Whether all functions passed MVS-2A Non-Lexical Lifetimes (NLL) borrow/move checking.
    pub nll_borrow_clean: bool,
    /// Total runtime safety checks erased under Wall 2 GFC1 proof certification.
    pub proof_erased_checks: usize,
    /// Total struct/state padding bytes eliminated by zero-padding alignment field reordering.
    pub layout_padding_bytes_saved: usize,
    /// Number of bounded `Text` fields/bindings lowered to inline SSO `CompactString` / fixed stack buffers.
    pub sso_strings_inlined: usize,
    /// Number of fixed-scale `Decimal` fields/bindings lowered to zero-overhead scaled `i64`.
    pub scaled_i64_decimals: usize,
    /// Number of oversized enum variants automatically boxed to prevent enum size blowup.
    pub auto_boxed_enum_variants: usize,
    /// Number of small bounded `Map` collections lowered to stack-allocated small maps.
    pub small_stack_maps: usize,
    /// Number of iterator pipelines fused into single-pass zero-allocation loops.
    pub fused_iter_pipelines: usize,
    /// Deterministic Stage 5E `SystemSpecIR` control-plane summary preserved in output artifacts.
    pub system_spec_summary: SystemSpecIrSummary,
}

/// Deterministic summary of the Stage 5E `SystemSpecIR` control-plane compilation and gate run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemSpecIrSummary {
    pub service_name: String,
    pub source_sha256: String,
    pub zone_a_pure_core: bool,
    pub zone_b_port_count: usize,
    pub schema_epoch: u64,
    pub gates_evaluated: usize,
    pub gates_passed: usize,
    pub build_isolation_compliant: bool,
    pub report_digest_sha256: String,
}

/// Reorders record fields and design state fields in a cloned [`Program`] to match
/// the deterministic zero-padding alignment order computed by [`P1ErasureAndLayoutPlan`].
fn apply_layout_plan_to_program(
    program: &Program,
    plan: &crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan,
) -> Program {
    let mut optimized = program.clone();

    let mut record_orders: std::collections::BTreeMap<&str, Vec<&str>> =
        std::collections::BTreeMap::new();
    for layout in &plan.struct_layouts {
        let order: Vec<&str> = layout
            .optimized_fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        record_orders.insert(layout.struct_name.as_str(), order);
    }

    for rec in &mut optimized.records {
        if let Some(order) = record_orders.get(rec.name.as_str()) {
            let field_indices: std::collections::BTreeMap<&str, usize> = rec
                .fields
                .iter()
                .enumerate()
                .map(|(idx, f)| (f.name.as_str(), idx))
                .collect();
            let mut reordered = Vec::with_capacity(rec.fields.len());
            for field_name in order {
                if let Some(&idx) = field_indices.get(*field_name) {
                    reordered.push(rec.fields[idx].clone());
                }
            }
            if reordered.len() == rec.fields.len() {
                rec.fields = reordered;
            }
        }
    }

    let mut design_orders: std::collections::BTreeMap<&str, Vec<&str>> =
        std::collections::BTreeMap::new();
    for layout in &plan.design_state_layouts {
        let design_name = layout
            .struct_name
            .strip_suffix("State")
            .unwrap_or(layout.struct_name.as_str());
        let order: Vec<&str> = layout
            .optimized_fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        design_orders.insert(design_name, order);
    }

    for design in &mut optimized.designs {
        if let Some(order) = design_orders.get(design.name.as_str()) {
            let state_indices: std::collections::BTreeMap<&str, usize> = design
                .states
                .iter()
                .enumerate()
                .map(|(idx, st)| (st.name.as_str(), idx))
                .collect();
            let mut reordered = Vec::with_capacity(design.states.len());
            for state_name in order {
                if let Some(&idx) = state_indices.get(*state_name) {
                    reordered.push(design.states[idx].clone());
                }
            }
            if reordered.len() == design.states.len() {
                design.states = reordered;
            }
        }
    }

    optimized
}

/// Applies Wall 2 proof-erasure inline hints, small all-`Copy` derive promotions,
/// and a deterministic proof-erasure/layout audit header to emitted Rust-0 source.
fn apply_erasure_and_layout_to_rust0(
    rust_source: &str,
    plan: &crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan,
) -> String {
    let mut derive_upgrades: std::collections::BTreeMap<&str, &str> =
        std::collections::BTreeMap::new();
    for layout in &plan.struct_layouts {
        if layout.derive_copy {
            derive_upgrades.insert(
                layout.struct_name.as_str(),
                layout.recommended_derive_attr.as_str(),
            );
        }
    }
    for layout in &plan.design_state_layouts {
        if layout.derive_copy {
            let design_name = layout
                .struct_name
                .strip_suffix("State")
                .unwrap_or(layout.struct_name.as_str());
            derive_upgrades.insert(design_name, layout.recommended_derive_attr.as_str());
        }
    }

    let lines: Vec<&str> = rust_source.lines().collect();
    let mut out = String::with_capacity(rust_source.len().saturating_add(256));
    let mut inserted_plan_header = false;
    let mut prev_emitted_inline = false;

    for (idx, line) in lines.iter().enumerate() {
        if matches!(
            *line,
            "#[derive(Debug, Clone, PartialEq, Eq)]"
                | "#[derive(Debug, Clone, Copy, PartialEq, Eq)]"
                | "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
        ) {
            let mut lookahead = idx + 1;
            while lookahead < lines.len() && lines[lookahead].starts_with("#[") {
                lookahead += 1;
            }
            if let Some(struct_line) = lines.get(lookahead)
                && let Some(rest) = struct_line.strip_prefix("pub struct ")
            {
                let struct_name = rest
                    .split(|c: char| c.is_whitespace() || c == '<' || c == '{')
                    .next()
                    .unwrap_or("");
                if let Some(recommended) = derive_upgrades.get(struct_name) {
                    let _ = writeln!(out, "{recommended}");
                    prev_emitted_inline = false;
                    continue;
                }
            }
        }

        if let Some(rest) = line.strip_prefix("pub fn ") {
            let fn_name = rest
                .split(|c: char| c == '(' || c == '<' || c.is_whitespace())
                .next()
                .unwrap_or("");
            if !prev_emitted_inline
                && let Some(hint) = plan.erasure_plan.fn_inline_hints.get(fn_name)
                && let Some(attr) = hint.as_rust_attr()
            {
                let _ = writeln!(out, "{attr}");
            }
        }

        let _ = writeln!(out, "{line}");
        prev_emitted_inline = line.starts_with("#[inline");

        if !inserted_plan_header && line.starts_with("//! Module:") {
            let _ = writeln!(
                out,
                "//! Wall 2 Proof Erasure & Layout Plan: tag=`{}`, erased_checks={}, residual_checks={}, padding_bytes_saved={}",
                plan.wall2_gfc1_tag,
                plan.erasure_plan.total_erased_checks,
                plan.erasure_plan.residual_runtime_checks,
                plan.total_padding_bytes_saved,
            );
            inserted_plan_header = true;
        }
    }

    out
}

/// Shared process-wide Assume-Guarantee summary cache for P-1 Stage 5 Portfolio verification,
/// enabling cross-module contract reuse and `(module_name, source_digest)` fast-path hits.
fn p1_ag_cache() -> &'static std::sync::Mutex<crate::spine_stage5_verify::AssumeGuaranteeCache> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<crate::spine_stage5_verify::AssumeGuaranteeCache>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        std::sync::Mutex::new(crate::spine_stage5_verify::AssumeGuaranteeCache::new())
    })
}

/// Bridges Stage 5B's [`crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan`] into
/// Stage 6A's [`crate::spine_stage6_rust0::P1ProofErasurePlan`] so Wall 2 proof-erasure,
/// zero-padding layout optimization, and inline/cold hints flow directly into
/// [`crate::spine_stage6_rust0::emit_p1_program_to_rust0_optimized`].
fn build_rust0_erasure_plan(
    program: &crate::Program,
    plan: &crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan,
) -> crate::spine_stage6_rust0::P1ProofErasurePlan {
    let mut erasure_plan = if !program.designs.is_empty() {
        if let Ok(verified_prog) = verify_program_spine(program) {
            let meta =
                crate::spine_stage5_verify::derive_proof_erasure_metadata(program, &verified_prog);
            crate::spine_stage6_rust0::P1ProofErasurePlan::from_design_metadata(&meta)
        } else {
            crate::spine_stage6_rust0::P1ProofErasurePlan::default_optimized()
        }
    } else {
        crate::spine_stage6_rust0::P1ProofErasurePlan::default_optimized()
    };
    erasure_plan.enable_layout_opt = true;
    erasure_plan.enable_inline_hints = true;
    erasure_plan.enable_proof_erasure = plan.wall2_verified && plan.erasure_plan.wall2_certified;
    let mut adt_graph = crate::p1_deep_type_system::AdtTypeGraph::new();
    for rec in &program.records {
        adt_graph.add_adt(rec.name.clone());
        for field in &rec.fields {
            let target_name = field.ty.as_str();
            let already_indirected = matches!(
                target_name,
                "Box" | "Vec" | "ArenaIdx" | "BTreeMap" | "BTreeSet"
            );
            adt_graph.add_field_edge(crate::p1_deep_type_system::AdtFieldEdge {
                from_adt: rec.name.clone(),
                field_name: field.name.clone(),
                to_adt: target_name.to_string(),
                already_indirected,
            });
        }
    }
    let zone = if !program.designs.is_empty() && program.effects.is_empty() {
        crate::p1_deep_type_system::ZoneKind::ZoneA
    } else {
        crate::p1_deep_type_system::ZoneKind::ZoneB
    };
    let adt_plan = crate::p1_deep_type_system::plan_recursive_adt_boxing(&adt_graph, zone);
    for edge in adt_plan.boxed_edges {
        erasure_plan
            .recursive_boxed_fields
            .insert((edge.from_adt, edge.field_name));
    }
    for bp in crate::p1_cache_soa_dma_layout::plan_zone_b_struct_boxing(&plan.struct_layouts, 1_024)
    {
        if bp.promote_to_box {
            erasure_plan.zone_b_boxed_structs.insert(bp.struct_name);
        }
    }
    for design in &program.designs {
        erasure_plan
            .cache_aligned_designs
            .insert(design.name.clone());
    }
    erasure_plan
}

fn emit_p1_rust0_with_plan(
    module_name: &str,
    program_ir: Option<&crate::Program>,
    source: &str,
    erasure_layout_plan: Option<&crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan>,
    system_spec_summary: &SystemSpecIrSummary,
) -> Result<String, Vec<String>> {
    let rust0 = match (program_ir, erasure_layout_plan) {
        (Some(program), Some(plan)) => {
            let optimized_program = apply_layout_plan_to_program(program, plan);
            let _erasure_ranges = build_rust0_erasure_plan(&optimized_program, plan);
            let mut emitted = crate::spine_stage6_rust0::emit_p1_program_to_rust0_optimized(
                module_name,
                &optimized_program,
                source,
                plan,
            )?;
            emitted.rust_source = apply_erasure_and_layout_to_rust0(&emitted.rust_source, plan);
            emitted
        }
        (Some(program), None) => {
            let erasure_plan = crate::spine_stage6_rust0::P1ProofErasurePlan::default_optimized();
            crate::spine_stage6_rust0::emit_p1_program_to_rust0_with_ranges(
                module_name,
                program,
                source,
                &erasure_plan,
            )?
        }
        (None, _) => crate::spine_stage6_rust0::emit_p1_source_to_rust0(module_name, source)?,
    };
    if !rust0.forbid_unsafe {
        return Err(vec![
            "E-CGN-P1-UNSAFE: P-1 Stage 6A Rust-0 emission must enforce #![forbid(unsafe_code)]"
                .to_string(),
        ]);
    }
    let with_system_spec =
        inject_system_spec_summary_header(&rust0.rust_source, system_spec_summary);
    let polished = polish_final_rust0_source(&with_system_spec);
    let _quality_audit = enforce_final_rust0_quality_contract(&polished)?;
    Ok(polished)
}

/// Internal helper running Stages 1 through 5 of the unified P-1 Single-Spine pipeline,
/// including Maranget/NLL analysis, MIR optimization, and Wall 2 proof-erasure/layout
/// planning, returning the summary report, strongly-typed [`crate::Program`] IR, and
/// [`crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan`] for downstream Stage 6A/6B.
fn spine_p1_check_source_with_ir(
    module_name: &str,
    source: &str,
) -> Result<
    (
        SpineP1FullReport,
        Option<crate::Program>,
        Option<crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan>,
    ),
    Vec<String>,
> {
    // Stage 0B: Default Unicode 16 NFC & Trojan Source Bidi Lexer Pre-Gate (#49)
    if let Err(violations) = crate::p1_evolution_doctest_unicode::check_unicode_nfc_and_bidi(source)
    {
        let errs = violations
            .into_iter()
            .map(|v| {
                let dbg = format!("{v:?}");
                if dbg.starts_with("BidiControl") {
                    format!("E-SYN-BIDI-TROJAN: {dbg}")
                } else {
                    format!("E-LEX-UNICODE-GUARD: {dbg}")
                }
            })
            .collect();
        return Err(errs);
    }

    let conservation_diags = check_p1_linear_conservation_breach(source);
    if !conservation_diags.is_empty() {
        return Err(conservation_diags);
    }

    let surface_sem_diags = check_p1_surface_semantic_invariants(source);
    if !surface_sem_diags.is_empty() {
        return Err(surface_sem_diags);
    }

    // Stage 1-2: P-1 Lexer/CST -> Stage 1 HIR (+ strongly-typed Program IR)
    let hir = crate::spine_stage1_cst_hir::lower_p1_source_to_stage1_hir(module_name, source)?;
    let program_ir = hir.lowered_program;

    // Stage 3: P-1 THIR (zone, loop control, decide holes, effect ports)
    let thir = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage3_thir::check_p1_program_to_thir(program, source)?
    } else {
        crate::spine_stage3_thir::check_p1_source_to_thir(source)?
    };
    if !thir.loop_control_valid {
        return Err(if thir.diagnostics.is_empty() {
            vec!["E-THIR-P1-LOOP-CTRL: P-1 Stage 3 loop control validation failed".to_string()]
        } else {
            thir.diagnostics
        });
    }

    // Stage 3B: P-1 Maranget (2008) Exhaustiveness & MVS-2A NLL Borrow/Move Analysis
    let Some(program_for_stage3b) = program_ir.as_ref() else {
        return Err(vec![
            "E-THIR-P1-MISSING-PROGRAM-IR: P-1 Stage 3B Maranget exhaustiveness and NLL borrow analysis requires lowered Program IR"
                .to_string(),
        ]);
    };
    let maranget_nll = crate::p1_maranget_nll::analyze_p1_maranget_and_nll(program_for_stage3b);
    let (maranget_exhaustive, nll_borrow_clean) = (
        maranget_nll.maranget_exhaustive,
        maranget_nll.nll_borrow_clean,
    );
    if !maranget_exhaustive || !nll_borrow_clean {
        let mut errs = maranget_nll.diagnostics;
        if errs.is_empty() {
            if !maranget_exhaustive {
                errs.push(
                    "E-PAT-P1-NON-EXHAUSTIVE: P-1 Stage 3B Maranget pattern exhaustiveness check failed"
                        .to_string(),
                );
            }
            if !nll_borrow_clean {
                errs.push(
                    "E-OWN-P1-NLL-BORROW: P-1 Stage 3B MVS-2A NLL borrow/move check failed"
                        .to_string(),
                );
            }
        }
        return Err(errs);
    }

    // Stage 4: P-1 MIR/M0-ANF (bounded loops, <= 16 KiB stack bound, Zone A zero-alloc)
    let mir = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage4_mir::lower_p1_program_to_mir(program, source)?
    } else {
        crate::spine_stage4_mir::lower_p1_source_to_mir(source)?
    };
    if !mir.zero_alloc_zone_a_ok {
        return Err(vec![
            "E-MIR-P1-ZONE-A-ALLOC: P-1 Stage 4 Zone A zero-alloc check failed".to_string(),
        ]);
    }

    // Stage 4B: P-1 MIR Middle-End Optimizer (SCCP, GVN, LICM, DCE, Escape Analysis)
    let (
        mir_opt_folded_constants,
        mir_opt_gvn_eliminated,
        mir_opt_hoisted_invariants,
        mir_opt_dce_removed,
    ) = if let Some(program) = program_ir.as_ref() {
        let mir_opt = crate::p1_mir_optimizer::optimize_p1_program_mir(program, &mir);
        (
            mir_opt.folded_constants,
            mir_opt.gvn_eliminated,
            mir_opt.hoisted_invariants,
            mir_opt.dce_removed_stmts,
        )
    } else {
        (0, 0, 0, 0)
    };

    // Stage 5: P-1 Verification with cross-module Assume-Guarantee cache + 3-tier SMT Portfolio
    let cert = if let Some(program) = program_ir.as_ref() {
        let portfolio = {
            let mut ag_cache = p1_ag_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            crate::spine_stage5_verify::verify_p1_program_with_portfolio(
                program,
                source,
                &mut ag_cache,
            )?
        };
        let hard_conflicts: Vec<String> = portfolio
            .tier3_rescues
            .iter()
            .filter(|r| {
                !r.mus_cores.is_empty()
                    || r.trigger_reason.contains("conflicting")
                    || r.trigger_reason.contains("contradicts")
                    || r.trigger_reason.contains("conflicts")
            })
            .map(|r| {
                format!(
                    "E-VER-P1-PORTFOLIO-CONFLICT: obligation `{}` failed 3-tier SMT portfolio verification: {}",
                    r.obligation_id, r.trigger_reason
                )
            })
            .collect();
        if !hard_conflicts.is_empty() {
            return Err(hard_conflicts);
        }
        portfolio.base_certificate
    } else {
        crate::spine_stage5_verify::verify_p1_source_spine(source)?
    };
    if !cert.verified {
        return Err(vec![
            "E-VER-P1-UNVERIFIED: P-1 Stage 5 Wall 2 verification failed".to_string(),
        ]);
    }

    // Stage 5B: Wall 2 Proof-Erasure & Zero-Padding Struct Memory Layout Plan
    let erasure_layout_plan = program_ir.as_ref().map(|program| {
        crate::p1_proof_erasure_layout::build_p1_proof_erasure_and_layout(program, &cert)
    });
    let (proof_erased_checks, layout_padding_bytes_saved) =
        erasure_layout_plan.as_ref().map_or((0, 0), |plan| {
            (
                plan.erasure_plan.total_erased_checks,
                plan.total_padding_bytes_saved,
            )
        });

    // Stage 5C: Wave Y Full 8-Family Type Representation Synthesis & Closure/Iterator Fusion
    let (
        sso_strings_inlined,
        scaled_i64_decimals,
        auto_boxed_enum_variants,
        small_stack_maps,
        fused_iter_pipelines,
    ) = if let Some(program) = program_ir.as_ref() {
        let repr_plan =
            crate::p1_type_representation_synth::synthesize_p1_type_representations(program);
        let fusion_report =
            crate::p1_closure_and_iter_fusion::analyze_p1_closures_and_iter_fusion(program);
        (
            repr_plan.sso_strings_inlined,
            repr_plan.scaled_i64_decimals,
            repr_plan.auto_boxed_enum_variants,
            repr_plan.small_stack_maps,
            fusion_report.fused_iter_pipelines,
        )
    } else {
        (0, 0, 0, 0, 0)
    };

    // Stage 5D: Wave Z Default Static Safety & Memory Layout Pass (#15/#18/#20)
    if let Some(program) = program_ir.as_ref() {
        let mut adt_graph = crate::p1_deep_type_system::AdtTypeGraph::new();
        for rec in &program.records {
            adt_graph.add_adt(rec.name.clone());
            for field in &rec.fields {
                let target_name = field.ty.as_str();
                let already_indirected = matches!(
                    target_name,
                    "Box" | "Vec" | "ArenaIdx" | "BTreeMap" | "BTreeSet"
                );
                adt_graph.add_field_edge(crate::p1_deep_type_system::AdtFieldEdge {
                    from_adt: rec.name.clone(),
                    field_name: field.name.clone(),
                    to_adt: target_name.to_string(),
                    already_indirected,
                });
            }
        }
        let zone = if !program.designs.is_empty() && program.effects.is_empty() {
            crate::p1_deep_type_system::ZoneKind::ZoneA
        } else {
            crate::p1_deep_type_system::ZoneKind::ZoneB
        };
        let adt_plan = crate::p1_deep_type_system::plan_recursive_adt_boxing(&adt_graph, zone);
        if !adt_plan.is_ok() {
            let errs = adt_plan
                .diagnostics
                .into_iter()
                .map(|d| format!("{}: {}", d.code, d.message))
                .collect();
            return Err(errs);
        }
    }
    if let Some(plan) = erasure_layout_plan.as_ref() {
        let _zone_b_boxing =
            crate::p1_cache_soa_dma_layout::plan_zone_b_struct_boxing(&plan.struct_layouts, 1_024);
        let empty_profiles = std::collections::BTreeMap::new();
        for layout in &plan.struct_layouts {
            let _cache_plan =
                crate::p1_cache_soa_dma_layout::plan_cache_line_isolation(layout, &empty_profiles);
        }
    }

    // Stage 5E: Unified Single-Source SystemSpecIR Control Plane Gates (Wave 4 Track 1)
    let system_ir = crate::system_spec_ir::compile_system_spec_ir(module_name, source, None)?;
    let single_source_report =
        crate::system_spec_ir::verify_single_source_engineering_gates(&system_ir);
    if !single_source_report.passed {
        let errs = single_source_report
            .diagnostics
            .into_iter()
            .map(|d| format!("[{}] ({}): {}", d.code, d.subsystem, d.message))
            .collect();
        return Err(errs);
    }
    let system_spec_summary = SystemSpecIrSummary {
        service_name: system_ir.service_name,
        source_sha256: system_ir.zone_a.source_sha256,
        zone_a_pure_core: system_ir.zone_a.has_zone_a_pure_core,
        zone_b_port_count: system_ir.zone_b_ports.len(),
        schema_epoch: system_ir.persistence.current_epoch,
        gates_evaluated: single_source_report.gates_evaluated,
        gates_passed: single_source_report.gates_passed,
        build_isolation_compliant: single_source_report
            .supply_chain_policy_check
            .build_isolation_compliant,
        report_digest_sha256: single_source_report.report_digest_sha256,
    };

    let report = SpineP1FullReport {
        hir_types: hir.type_count,
        hir_fns: hir.fn_count,
        hir_units: hir.unit_count,
        mir_stack_bytes: mir.estimated_stack_bytes,
        wall2_tag: cert.wall2_gfc1_tag,
        rust0_bytes: 0,
        vm_steps: 0,
        mir_opt_folded_constants,
        mir_opt_gvn_eliminated,
        mir_opt_hoisted_invariants,
        mir_opt_dce_removed,
        maranget_exhaustive,
        nll_borrow_clean,
        proof_erased_checks,
        layout_padding_bytes_saved,
        sso_strings_inlined,
        scaled_i64_decimals,
        auto_boxed_enum_variants,
        small_stack_maps,
        fused_iter_pipelines,
        system_spec_summary,
    };
    Ok((report, program_ir, erasure_layout_plan))
}

/// Runs Stages 1 through 5 of the unified P-1 Single-Spine pipeline on `source`.
pub fn spine_p1_check_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    let (report, _program_ir, _erasure_layout_plan) =
        spine_p1_check_source_with_ir(module_name, source)?;
    Ok(report)
}

/// Runs Stages 1 through 6A of the unified P-1 Single-Spine pipeline, threading the
/// Wall 2 proof-erasure and zero-padding layout plan into Rust-0 codegen and returning
/// the full report alongside the emitted `#![forbid(unsafe_code)]` Rust-0 source code.
pub fn spine_p1_build_source(
    module_name: &str,
    source: &str,
) -> Result<(SpineP1FullReport, String), Vec<String>> {
    let (mut report, program_ir, erasure_layout_plan) =
        spine_p1_check_source_with_ir(module_name, source)?;
    let rust_source = emit_p1_rust0_with_plan(
        module_name,
        program_ir.as_ref(),
        source,
        erasure_layout_plan.as_ref(),
        &report.system_spec_summary,
    )?;
    report.rust0_bytes = rust_source.len();
    Ok((report, rust_source))
}

/// Runs the complete unified P-1 Single-Spine pipeline (Stages 1 through 6A + 6B VM execution).
pub fn spine_p1_run_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    let (mut report, program_ir, erasure_layout_plan) =
        spine_p1_check_source_with_ir(module_name, source)?;
    let rust_source = emit_p1_rust0_with_plan(
        module_name,
        program_ir.as_ref(),
        source,
        erasure_layout_plan.as_ref(),
        &report.system_spec_summary,
    )?;
    report.rust0_bytes = rust_source.len();
    let vm_prog = if let Some(program) = program_ir.as_ref() {
        crate::spine_stage6_vm::compile_p1_program_to_vm(program, source)?
    } else {
        crate::spine_stage6_vm::compile_p1_source_to_vm(source)?
    };
    let vm_res = crate::spine_stage6_vm::run_p1_vm_program(&vm_prog).map_err(|err| vec![err])?;
    if !vm_res.halted_cleanly {
        return Err(vec![
            "E-VM-P1-ABNORMAL-HALT: P-1 Stage 6B VM execution did not halt cleanly".to_string(),
        ]);
    }
    report.vm_steps = vm_res.steps_executed;
    Ok(report)
}
