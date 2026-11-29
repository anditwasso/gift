// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Unified Single-Spine P-1 end-to-end check, build, and VM run driver.

use super::SpinePipelineConfig;
use super::mir_opt::{check_target_stack_budget, plan_program_recursive_adt_boxing};
use super::p1_surface_checks::{
    check_p1_linear_conservation_breach, check_p1_surface_semantic_invariants,
};
use super::rust0_quality::{
    enforce_final_rust0_quality_contract_with_limits, inject_system_spec_summary_header,
    polish_final_rust0_source_with_limits,
};
use crate::Program;
use serde::{Deserialize, Serialize};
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

/// The exact program accepted by Stages 1 through 5.
///
/// Consumers may read the program or its report. Only the spine can construct this
/// result, so a consumer does not need to lower the source again after checking it.
#[derive(Debug)]
pub struct SpineP1CheckedProgram {
    program: Program,
    report: SpineP1FullReport,
    erasure_layout_plan: Option<crate::proof_erasure_layout::P1ErasureAndLayoutPlan>,
}

impl SpineP1CheckedProgram {
    #[must_use]
    pub fn program(&self) -> &Program {
        &self.program
    }

    #[must_use]
    pub fn report(&self) -> &SpineP1FullReport {
        &self.report
    }
}

/// Reorders record fields and design state fields in a cloned [`Program`] to match
/// the deterministic zero-padding alignment order computed by [`P1ErasureAndLayoutPlan`].
fn apply_layout_plan_to_program(
    program: &Program,
    plan: &crate::proof_erasure_layout::P1ErasureAndLayoutPlan,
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
    plan: &crate::proof_erasure_layout::P1ErasureAndLayoutPlan,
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

fn emit_p1_rust0_with_plan(
    module_name: &str,
    program: &Program,
    source: &str,
    erasure_layout_plan: Option<&crate::proof_erasure_layout::P1ErasureAndLayoutPlan>,
    system_spec_summary: &SystemSpecIrSummary,
    config: &SpinePipelineConfig,
) -> Result<String, Vec<String>> {
    let rust0 = match erasure_layout_plan {
        Some(plan) if config.enable_layout_opt && config.enable_proof_erasure => {
            let optimized_program = apply_layout_plan_to_program(program, plan);
            let mut emitted = crate::spine_stage6_rust0::emit_p1_program_to_rust0_optimized(
                module_name,
                &optimized_program,
                source,
                plan,
            )?;
            emitted.rust_source = apply_erasure_and_layout_to_rust0(&emitted.rust_source, plan);
            emitted
        }
        Some(plan) => {
            let lowered_program = if config.enable_layout_opt {
                apply_layout_plan_to_program(program, plan)
            } else {
                program.clone()
            };
            let mut erasure_plan =
                crate::spine_stage6_rust0::P1ProofErasurePlan::default_optimized();
            erasure_plan.enable_layout_opt = config.enable_layout_opt;
            erasure_plan.enable_proof_erasure = config.enable_proof_erasure
                && plan.wall2_verified
                && plan.erasure_plan.wall2_certified;
            crate::spine_stage6_rust0::emit_p1_program_to_rust0_with_ranges(
                module_name,
                &lowered_program,
                source,
                &erasure_plan,
            )?
        }
        None => {
            let mut erasure_plan =
                crate::spine_stage6_rust0::P1ProofErasurePlan::default_optimized();
            erasure_plan.enable_layout_opt = config.enable_layout_opt;
            erasure_plan.enable_proof_erasure = false;
            crate::spine_stage6_rust0::emit_p1_program_to_rust0_with_ranges(
                module_name,
                program,
                source,
                &erasure_plan,
            )?
        }
    };
    if !rust0.forbid_unsafe {
        return Err(vec![
            "E-CGN-P1-UNSAFE: P-1 Stage 6A Rust-0 emission must enforce #![forbid(unsafe_code)]"
                .to_string(),
        ]);
    }
    let with_system_spec =
        inject_system_spec_summary_header(&rust0.rust_source, system_spec_summary);
    let polished =
        polish_final_rust0_source_with_limits(&with_system_spec, &config.rust0_mechanization);
    let _quality_audit =
        enforce_final_rust0_quality_contract_with_limits(&polished, &config.rust0_mechanization)?;
    Ok(polished)
}

/// Resolves 1-based `(line, col)` coordinates into a canonical [`crate::Span`] with exact byte offsets.
fn span_from_line_col(source: &str, line: usize, col: usize) -> crate::Span {
    let target_line = line.max(1);
    let target_col = col.max(1);
    let mut line_start_byte: usize = 0;
    for (idx, raw_line) in source.split_inclusive('\n').enumerate() {
        if idx + 1 == target_line {
            let trimmed = raw_line.trim_end_matches(['\r', '\n']);
            let mut rel_start = trimmed.len();
            let mut seen_chars: usize = 0;
            for (byte_pos, _) in trimmed.char_indices() {
                seen_chars += 1;
                if seen_chars == target_col {
                    rel_start = byte_pos;
                    break;
                }
            }
            let rel_end = trimmed.trim_end().len().max(rel_start);
            return crate::Span::new(
                line_start_byte + rel_start,
                line_start_byte + rel_end,
                target_line,
                target_col,
            );
        }
        line_start_byte += raw_line.len();
    }
    crate::Span::new(0, 0, target_line, target_col)
}

/// Locates a `type <name>` or `unit <name>` declaration in `source` as a fallback span anchor.
fn find_type_decl_span_in_source(source: &str, type_name: &str) -> Option<crate::Span> {
    let mut line_start_byte: usize = 0;
    for (idx, raw_line) in source.split_inclusive('\n').enumerate() {
        let trimmed = raw_line.trim_end_matches(['\r', '\n']);
        let code = trimmed.trim_start();
        if (code.starts_with("type ")
            || code.starts_with("pub type ")
            || code.starts_with("unit ")
            || code.starts_with("pub unit "))
            && let Some(pos) = trimmed.find(type_name)
        {
            let col = trimmed
                .get(..pos)
                .map_or(1, |prefix| prefix.chars().count() + 1);
            return Some(crate::Span::new(
                line_start_byte + pos,
                line_start_byte + pos + type_name.len(),
                idx + 1,
                col,
            ));
        }
        line_start_byte += raw_line.len();
    }
    None
}

/// Converts a legacy stage diagnostic string into a structured [`crate::FrontendDiag`].
fn diag_from_str(raw: &str, source: &str, default_code: &str) -> crate::FrontendDiag {
    if let Some(after_open) = raw.strip_prefix('[')
        && let Some((code, rest)) = after_open.split_once("] ")
    {
        if let Some((msg_part, loc_suffix)) = rest.rsplit_once(" (")
            && let Some(inner) = loc_suffix.strip_suffix(')')
            && let Some((l_str, c_str)) = inner.split_once(':')
            && let (Ok(line), Ok(col)) = (l_str.parse::<usize>(), c_str.parse::<usize>())
        {
            return crate::FrontendDiag::new(
                code.trim(),
                msg_part.trim(),
                span_from_line_col(source, line, col),
            );
        }
        return crate::FrontendDiag::new(code.trim(), rest.trim(), crate::Span::zero());
    }

    let mut parts = raw.splitn(4, ':');
    if let (Some(code), Some(l_str), Some(c_str), Some(msg)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
        && let (Ok(line), Ok(col)) = (l_str.trim().parse::<usize>(), c_str.trim().parse::<usize>())
    {
        return crate::FrontendDiag::new(
            code.trim(),
            msg.trim(),
            span_from_line_col(source, line, col),
        );
    }

    if let Some((code, msg)) = raw.split_once(':') {
        let code_trimmed = code.trim();
        if code_trimmed.starts_with("E-") || code_trimmed.starts_with("W-") {
            return crate::FrontendDiag::new(code_trimmed, msg.trim(), crate::Span::zero());
        }
    }

    crate::FrontendDiag::new(default_code, raw.trim(), crate::Span::zero())
}

impl SpineP1CheckedProgram {
    /// Runs Stages 1 through 5 and returns structured [`crate::FrontendDiag`] entries
    /// preserving exact error codes and source spans without flattening to strings.
    pub fn compile_source_structured(
        module_name: &str,
        source: &str,
        config: &SpinePipelineConfig,
    ) -> Result<SpineP1CheckedProgram, Vec<crate::FrontendDiag>> {
        config
            .validate()
            .map_err(|err| vec![diag_from_str(&err, source, "E-LIMIT-STACK-LAW")])?;

        // Stage 0B: Default Unicode 16 NFC & Trojan Source Bidi Lexer Pre-Gate (#49)
        if let Err(violations) = crate::evolution_doctest_unicode::check_unicode_nfc_and_bidi(source)
        {
            let errs = violations
                .into_iter()
                .map(|v| {
                    let dbg = format!("{v:?}");
                    let code = if dbg.starts_with("BidiControl") {
                        "E-SYN-BIDI-TROJAN"
                    } else {
                        "E-LEX-UNICODE-GUARD"
                    };
                    crate::FrontendDiag::new(code, dbg, crate::Span::zero())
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
        let hir = crate::spine_stage1_cst_hir::P1Stage1HirOutput::lower_p1_source_to_stage1_hir_structured(
            module_name,
            source,
        )?;
        let program_ir = hir.lowered_program.ok_or_else(|| {
            vec![crate::FrontendDiag::new(
                "E-THIR-P1-MISSING-PROGRAM-IR",
                "P-1 Stage 3 requires lowered Program IR",
                crate::Span::zero(),
            )]
        })?;
        let program = &program_ir;

        // Stage 3: P-1 THIR (zone, loop control, decide holes, effect ports)
        let thir = crate::spine_stage3_thir::check_p1_program_to_thir(program, source).map_err(
            |errs| {
                errs.into_iter()
                    .map(|e| diag_from_str(&e, source, "E-THIR-P1-CHECK"))
                    .collect::<Vec<_>>()
            },
        )?;
        if !thir.loop_control_valid {
            return Err(if thir.diagnostics.is_empty() {
                vec![crate::FrontendDiag::new(
                    "E-THIR-P1-LOOP-CTRL",
                    "P-1 Stage 3 loop control validation failed",
                    crate::Span::zero(),
                )]
            } else {
                thir.diagnostics
                    .into_iter()
                    .map(|e| diag_from_str(&e, source, "E-THIR-P1-LOOP-CTRL"))
                    .collect()
            });
        }

        // Stage 3B: P-1 Maranget (2008) Exhaustiveness & MVS-2A NLL Borrow/Move Analysis
        let maranget_nll = crate::maranget_nll::analyze_p1_maranget_and_nll(program);
        let (maranget_exhaustive, nll_borrow_clean) = (
            maranget_nll.maranget_exhaustive,
            maranget_nll.nll_borrow_clean,
        );
        if !maranget_exhaustive || !nll_borrow_clean {
            let mut errs: Vec<crate::FrontendDiag> = maranget_nll
                .diagnostics
                .into_iter()
                .map(|e| diag_from_str(&e, source, "E-PAT-P1-NON-EXHAUSTIVE"))
                .collect();
            if errs.is_empty() {
                if !maranget_exhaustive {
                    errs.push(crate::FrontendDiag::new(
                        "E-PAT-P1-NON-EXHAUSTIVE",
                        "P-1 Stage 3B Maranget pattern exhaustiveness check failed",
                        crate::Span::zero(),
                    ));
                }
                if !nll_borrow_clean {
                    errs.push(crate::FrontendDiag::new(
                        "E-OWN-P1-NLL-BORROW",
                        "P-1 Stage 3B MVS-2A NLL borrow/move check failed",
                        crate::Span::zero(),
                    ));
                }
            }
            return Err(errs);
        }

        // Stage 4: P-1 MIR/M0-ANF (bounded loops, target-derived stack bound, Zone A zero-alloc)
        let mir = crate::spine_stage4_mir::lower_p1_program_to_mir(program, source).map_err(
            |errs| {
                errs.into_iter()
                    .map(|e| diag_from_str(&e, source, "E-MIR-P1-LOWER"))
                    .collect::<Vec<_>>()
            },
        )?;
        if !mir.zero_alloc_zone_a_ok {
            return Err(vec![crate::FrontendDiag::new(
                "E-MIR-P1-ZONE-A-ALLOC",
                "P-1 Stage 4 Zone A zero-alloc check failed",
                crate::Span::zero(),
            )]);
        }
        check_target_stack_budget(mir.estimated_stack_bytes, config)
            .map_err(|err| vec![diag_from_str(&err, source, "E-MEM-STACK-EXCEEDED")])?;

        // Stage 4B: P-1 MIR Middle-End Optimizer (SCCP, GVN, LICM, DCE, Escape Analysis)
        let (
            mir_opt_folded_constants,
            mir_opt_gvn_eliminated,
            mir_opt_hoisted_invariants,
            mir_opt_dce_removed,
        ) = if config.enable_mir_opt {
            let mir_opt = crate::mir_optimizer::optimize_p1_program_mir(program, &mir);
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
        let cert = {
            let portfolio = {
                let mut ag_cache = p1_ag_cache()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                crate::spine_stage5_verify::verify_p1_program_with_portfolio(
                    program,
                    source,
                    &mut ag_cache,
                )
                .map_err(|errs| {
                    errs.into_iter()
                        .map(|e| diag_from_str(&e, source, "E-VER-P1-VERIFY"))
                        .collect::<Vec<_>>()
                })?
            };
            let hard_conflicts: Vec<crate::FrontendDiag> = portfolio
                .tier3_rescues
                .iter()
                .filter(|r| {
                    !r.mus_cores.is_empty()
                        || r.trigger_reason.contains("conflicting")
                        || r.trigger_reason.contains("contradicts")
                        || r.trigger_reason.contains("conflicts")
                })
                .map(|r| {
                    crate::FrontendDiag::new(
                        "E-VER-P1-PORTFOLIO-CONFLICT",
                        format!(
                            "obligation `{}` failed 3-tier SMT portfolio verification: {}",
                            r.obligation_id, r.trigger_reason
                        ),
                        crate::Span::zero(),
                    )
                })
                .collect();
            if !hard_conflicts.is_empty() {
                return Err(hard_conflicts);
            }
            portfolio.base_certificate
        };
        if !cert.verified {
            return Err(vec![crate::FrontendDiag::new(
                "E-VER-P1-UNVERIFIED",
                "P-1 Stage 5 Wall 2 verification failed",
                crate::Span::zero(),
            )]);
        }

        // Stage 5B: Wall 2 Proof-Erasure & Zero-Padding Struct Memory Layout Plan
        let erasure_layout_plan = if config.enable_proof_erasure || config.enable_layout_opt {
            Some(crate::proof_erasure_layout::build_p1_proof_erasure_and_layout(program, &cert))
        } else {
            None
        };
        let (proof_erased_checks, layout_padding_bytes_saved) =
            erasure_layout_plan.as_ref().map_or((0, 0), |plan| {
                let erased = if config.enable_proof_erasure {
                    plan.erasure_plan.total_erased_checks
                } else {
                    0
                };
                let saved = if config.enable_layout_opt {
                    plan.total_padding_bytes_saved
                } else {
                    0
                };
                (erased, saved)
            });

        // Stage 5C: Wave Y Full 8-Family Type Representation Synthesis & Closure/Iterator Fusion
        let repr_plan =
            crate::type_representation_synth::synthesize_p1_type_representations(program);
        let fusion_report =
            crate::closure_and_iter_fusion::analyze_p1_closures_and_iter_fusion(program);
        let (
            sso_strings_inlined,
            scaled_i64_decimals,
            auto_boxed_enum_variants,
            small_stack_maps,
            fused_iter_pipelines,
        ) = (
            repr_plan.sso_strings_inlined,
            repr_plan.scaled_i64_decimals,
            repr_plan.auto_boxed_enum_variants,
            repr_plan.small_stack_maps,
            fusion_report.fused_iter_pipelines,
        );

        // Stage 5D: Wave Z Default Static Safety & Memory Layout Pass (#15/#18/#20)
        let adt_plan = plan_program_recursive_adt_boxing(program);
        if !adt_plan.is_ok() {
            let errs = adt_plan
                .diagnostics
                .into_iter()
                .map(|d| {
                    let span = d
                        .adt_cycle
                        .first()
                        .and_then(|adt_name| {
                            program
                                .records
                                .iter()
                                .find(|r| r.name == *adt_name)
                                .map(|r| r.span)
                                .filter(|s| s.line > 0 && s.col > 0)
                                .or_else(|| {
                                    program
                                        .enums
                                        .iter()
                                        .find(|e| e.name == *adt_name)
                                        .map(|e| e.span)
                                        .filter(|s| s.line > 0 && s.col > 0)
                                })
                                .or_else(|| find_type_decl_span_in_source(source, adt_name))
                        })
                        .unwrap_or_else(crate::Span::zero);
                    crate::FrontendDiag::new(d.code, d.message, span)
                })
                .collect();
            return Err(errs);
        }
        if let Some(plan) = erasure_layout_plan.as_ref() {
            let _zone_b_boxing = crate::cache_soa_dma_layout::plan_zone_b_struct_boxing(
                &plan.struct_layouts,
                config.zone_b_box_threshold_bytes,
            );
            let empty_profiles = std::collections::BTreeMap::new();
            for layout in &plan.struct_layouts {
                let _cache_plan =
                    crate::cache_soa_dma_layout::plan_cache_line_isolation(layout, &empty_profiles);
            }
        }

        // Stage 5E: Unified Single-Source SystemSpecIR Control Plane Gates (Wave 4 Track 1)
        let system_ir = crate::system_spec_ir::compile_system_spec_ir(module_name, source, None)
            .map_err(|errs| {
                errs.into_iter()
                    .map(|e| diag_from_str(&e, source, "E-SPEC-SYSTEM-IR"))
                    .collect::<Vec<_>>()
            })?;
        let single_source_report =
            crate::system_spec_ir::verify_single_source_engineering_gates(&system_ir);
        if !single_source_report.passed {
            let errs = single_source_report
                .diagnostics
                .into_iter()
                .map(|d| {
                    crate::FrontendDiag::new(
                        d.code,
                        format!("({}): {}", d.subsystem, d.message),
                        crate::Span::zero(),
                    )
                })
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
        Ok(SpineP1CheckedProgram {
            program: program_ir,
            report,
            erasure_layout_plan,
        })
    }

    /// Runs Stages 1 through 5 with the default spine configuration, returning structured
    /// [`crate::FrontendDiag`] entries on failure.
    pub fn check_source_structured(
        module_name: &str,
        source: &str,
    ) -> Result<SpineP1FullReport, Vec<crate::FrontendDiag>> {
        Self::compile_source_structured(module_name, source, &SpinePipelineConfig::default())
            .map(|checked| checked.report)
    }
}

/// Runs Stages 1 through 5 and retains the accepted program for downstream consumers.
pub fn spine_p1_compile_source_with_config(
    module_name: &str,
    source: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineP1CheckedProgram, Vec<String>> {
    SpineP1CheckedProgram::compile_source_structured(module_name, source, config).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| format!("[{}] {} ({}:{})", d.code, d.message, d.span.line, d.span.col))
            .collect()
    })
}

/// Compiles P-1 source with the default spine configuration.
pub fn spine_p1_compile_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1CheckedProgram, Vec<String>> {
    spine_p1_compile_source_with_config(module_name, source, &SpinePipelineConfig::default())
}

/// Runs Stages 1 through 5 of the unified P-1 Single-Spine pipeline on `source` under `config`.
pub fn spine_p1_check_source_with_config(
    module_name: &str,
    source: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineP1FullReport, Vec<String>> {
    spine_p1_compile_source_with_config(module_name, source, config).map(|checked| checked.report)
}

/// Runs Stages 1 through 5 of the unified P-1 Single-Spine pipeline on `source`.
pub fn spine_p1_check_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    spine_p1_check_source_with_config(module_name, source, &SpinePipelineConfig::default())
}

/// Runs Stages 1 through 6A of the unified P-1 Single-Spine pipeline under `config`,
/// threading the Wall 2 proof-erasure and zero-padding layout plan into Rust-0 codegen.
pub fn spine_p1_build_source_with_config(
    module_name: &str,
    source: &str,
    config: &SpinePipelineConfig,
) -> Result<(SpineP1FullReport, String), Vec<String>> {
    let SpineP1CheckedProgram {
        program,
        mut report,
        erasure_layout_plan,
    } = spine_p1_compile_source_with_config(module_name, source, config)?;
    let rust_source = emit_p1_rust0_with_plan(
        module_name,
        &program,
        source,
        erasure_layout_plan.as_ref(),
        &report.system_spec_summary,
        config,
    )?;
    report.rust0_bytes = rust_source.len();
    Ok((report, rust_source))
}

/// Runs Stages 1 through 6A of the unified P-1 Single-Spine pipeline, threading the
/// Wall 2 proof-erasure and zero-padding layout plan into Rust-0 codegen and returning
/// the full report alongside the emitted `#![forbid(unsafe_code)]` Rust-0 source code.
pub fn spine_p1_build_source(
    module_name: &str,
    source: &str,
) -> Result<(SpineP1FullReport, String), Vec<String>> {
    spine_p1_build_source_with_config(module_name, source, &SpinePipelineConfig::default())
}

/// Builds P-1 source and executes its `main` using the Stage 6 VM under `config`.
/// A library without `main` reports zero VM steps.
pub fn spine_p1_run_source_with_config(
    module_name: &str,
    source: &str,
    config: &SpinePipelineConfig,
) -> Result<SpineP1FullReport, Vec<String>> {
    let SpineP1CheckedProgram {
        program,
        mut report,
        erasure_layout_plan,
    } = spine_p1_compile_source_with_config(module_name, source, config)?;
    let rust_source = emit_p1_rust0_with_plan(
        module_name,
        &program,
        source,
        erasure_layout_plan.as_ref(),
        &report.system_spec_summary,
        config,
    )?;
    report.rust0_bytes = rust_source.len();
    if program
        .functions
        .iter()
        .any(|function| function.name == "main")
    {
        let vm_run = crate::spine_stage6_vm::run_program_on_vm(&program, "main", None)
            .map_err(|err| vec![err])?;
        report.vm_steps = vm_run.steps_executed;
    }
    Ok(report)
}

/// Runs the complete unified P-1 Single-Spine pipeline (Stages 1 through 6A + 6B VM execution).
pub fn spine_p1_run_source(
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    spine_p1_run_source_with_config(module_name, source, &SpinePipelineConfig::default())
}
