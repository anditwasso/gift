// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Flagship Spine Self-Verification Suite for Gift v1.0.
//!
//! Zero-I/O-dependency (`include_str!`) self-verification harness that exercises
//! all four canonical `.gift` flagship suite files in `examples/blueprints/`
//! plus an ergonomic v1.0 surface-syntax showcase through the entire 6-stage
//! single-spine compiler:
//!
//!   Stage 0: Surface ergonomics desugaring (`surface_desugarer`)
//!
//!   Stages 1–5: Lossless CST/HIR, THIR type/effect row checking, MIR/SSA +
//!   Maranget exhaustiveness, and Wall 2 `GFC1` conservation verification (`spine_driver`)
//!
//!   Stage 6A: Zero-`unsafe`, zero-alloc Rust 2024 codegen (`10,000 bps` audit via
//!   `rust_codegen_quality_auditor`)
//!
//!   Wire Contracts: Byte-exact `GFTSPAN1` + `GFI1` + `GFC1` roundtrip
//!   (`spine_wire_bundle_emitter`)
//!
//!   Stage 5 DST: 5,000-step (`100` seeds × `50` steps) deterministic `SplitMix64`
//!   simulation for `design` state machines (`spine_design_dst_verifier`)
//!
//!   Stage 6B: Deterministic `gift-vm` execution under exact static `wcf_upper`
//!   fuel bounds (`spine_driver::spine_run_source`)
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero filesystem I/O (all canonical `.gift` fixtures embedded via `include_str!`)
//!
//!   Pure `std` + existing `gift-v1-frontend` modules, zero floating-point, zero `HashMap`/`HashSet`

use gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR;
use gift_v1_frontend::rust_codegen_quality_auditor::audit_emitted_rust_artifact;
use gift_v1_frontend::spine_design_dst_verifier::{STAGE_DESIGN_DST, verify_and_simulate_design_spine};
use gift_v1_frontend::spine_driver::{STAGE_6_VM, UnifiedDiagnostic, spine_check_source, spine_run_source};
use gift_v1_frontend::spine_stage6_vm::run_program_on_vm_with_effects;
use gift_v1_frontend::spine_wire_bundle_emitter::{STAGE_WIRE_BUNDLE, build_and_package_wire_bundle};
use gift_v1_frontend::surface_desugarer::desugar_surface_gift;
use gift_v1_frontend::vm_full_compiler::{EffectHandlerTable, VmVal};
use serde::{Deserialize, Serialize};

const ERR_PREFIX_E_EFF: &str = "E-EFF-";
const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
const ERR_E_VM_EFFECTFUL_ENTRY: &str = "E-VM-EFFECTFUL-ENTRY";

/// Canonical flagship fixture 01: Settlement engine (`examples/blueprints/settlement_engine.gift`).
pub const SETTLEMENT_ENGINE_GIFT: &str =
    include_str!("../../../../examples/blueprints/settlement_engine.gift");

/// Canonical flagship fixture 02: Verified escrow design (`examples/blueprints/verified_escrow_design.gift`).
pub const VERIFIED_ESCROW_DESIGN_GIFT: &str =
    include_str!("../../../../examples/blueprints/verified_escrow_design.gift");

/// Canonical flagship fixture 03: Effectful audit pipeline (`examples/blueprints/effectful_audit_pipeline.gift`).
pub const EFFECTFUL_AUDIT_PIPELINE_GIFT: &str =
    include_str!("../../../../examples/blueprints/effectful_audit_pipeline.gift");

/// Canonical flagship fixture 04: Adversarial negatives (`tests/ui/fail/adversarial_negatives.gift`).
pub const ADVERSARIAL_NEGATIVES_GIFT: &str =
    include_str!("../../../../tests/ui/fail/adversarial_negatives.gift");

/// Ergonomic Gift v1.0 showcase exercising Stage 0 desugaring (pipes `|>`,
/// inline pipe closures `|v|`, or-patterns `.Basic | .Plus`, leading-dot
/// enum variants `.Enterprise`, and record spreads `{ ..base, tier: .Enterprise }`).
pub const ERGONOMIC_PIPELINE_SHOWCASE_GIFT: &str = r#"module showcase.ergonomic_pricing;

type Tier = Basic | Plus | Enterprise;

type Quote = {
    subtotal: Int,
    discount: Int,
    tier: Tier,
};

fn apply_discount(q: Quote) -> Int {
    return if q.subtotal > q.discount {
        q.subtotal -? q.discount
    } else {
        0
    };
}

fn tier_bonus(t: Tier) -> Int {
    return match t {
        .Basic | .Plus => 25,
        .Enterprise => 100,
    };
}

fn main() -> Int {
    let base = Quote {
        subtotal: 400,
        discount: 50,
        tier: .Basic,
    };
    let upgraded = Quote { ..base, tier: .Enterprise };
    let net = upgraded |> apply_discount |> |v| v +? 15;
    let bonus = tier_bonus(upgraded.tier);
    return net +? bonus;
}
"#;

/// Expected deterministic `gift-vm` return value for `01_settlement_engine.gift::main()`.
pub const EXPECTED_SETTLEMENT_ENGINE_VM: i128 = 3_970;

/// Expected deterministic `gift-vm` return value for `02_verified_escrow_design.gift::main()`.
pub const EXPECTED_VERIFIED_ESCROW_VM: i128 = 10_000;

/// Expected deterministic `gift-vm` return value for `03_effectful_audit_pipeline.gift::main()`
/// under `EffectHandlerTable::default()` (`3 × default_effect_evidence_tag("Audit")` = `3 × 17` = `51`).
pub const EXPECTED_EFFECTFUL_AUDIT_VM: i128 = 51;

/// Expected number of recorded `Audit.log` trace entries for `03_effectful_audit_pipeline.gift::main()`.
pub const EXPECTED_EFFECTFUL_AUDIT_TRACE_LEN: usize = 3;

/// Expected deterministic `gift-vm` return value for `ERGONOMIC_PIPELINE_SHOWCASE_GIFT::main()`.
pub const EXPECTED_ERGONOMIC_SHOWCASE_VM: i128 = 465;

/// Perfect Phase D static codegen quality score (8/8 invariants × 1,250 bps).
pub const PERFECT_QUALITY_BPS: u32 = 10_000;

/// Default multi-seed DST seed count for flagship `design` verification.
pub const FLAGSHIP_DST_SEEDS: usize = 100;

/// Default steps per seed for flagship `design` verification (`100 × 50 = 5,000`).
pub const FLAGSHIP_DST_STEPS_PER_SEED: usize = 50;

/// Stage identifier recorded when Stage 0 surface ergonomics desugaring runs.
pub const STAGE_0_DESUGAR: &str = "stage0_surface_desugar";

/// Stage identifier recorded when Stage 6B pure-VM effect containment is verified.
pub const STAGE_6_VM_CONTAINMENT: &str = "stage6_vm_effect_containment";

/// Per-program verification verdict produced by the flagship self-verification suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagshipProgramVerdict {
    pub file_name: String,
    pub stages_passed: Vec<String>,
    pub quality_score_bps: u32,
    pub vm_result: Option<i128>,
    pub wall2_designs_verified: usize,
    pub dst_transitions_verified: usize,
    pub wire_bundle_roundtrip_ok: bool,
}

/// Aggregated report across all flagship positive programs and adversarial negative blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpineSelfHostSuiteReport {
    pub positive_programs: Vec<FlagshipProgramVerdict>,
    pub negative_blocks_rejected: usize,
    pub all_passed: bool,
}

/// Runs the complete zero-I/O Flagship Spine Self-Verification Suite across all four
/// canonical `examples/blueprints/*.gift` files plus the ergonomic v1.0 showcase.
pub fn run_spine_flagship_self_host_suite() -> Result<SpineSelfHostSuiteReport, String> {
    let settlement = verify_settlement_engine()?;
    let escrow = verify_verified_escrow_design()?;
    let audit = verify_effectful_audit_pipeline()?;
    let ergonomic = verify_ergonomic_pipeline_showcase()?;
    let negative_blocks_rejected = verify_adversarial_negatives()?;

    let positive_programs = vec![settlement, escrow, audit, ergonomic];
    let all_positive_ok = positive_programs.iter().all(|v| {
        v.quality_score_bps == PERFECT_QUALITY_BPS
            && v.wire_bundle_roundtrip_ok
            && !v.stages_passed.is_empty()
    });
    let all_passed = all_positive_ok && negative_blocks_rejected >= 5;

    if !all_passed {
        return Err("flagship self-host suite invariants did not all pass".to_string());
    }

    Ok(SpineSelfHostSuiteReport {
        positive_programs,
        negative_blocks_rejected,
        all_passed,
    })
}

/// Verifies `01_settlement_engine.gift`: Stages 0–5, Stage 6A Rust-0 (`10,000 bps` audit),
/// `GFTSPAN1`/`GFI1`/`GFC1` wire bundle roundtrip, and Stage 6B `gift-vm` execution.
pub fn verify_settlement_engine() -> Result<FlagshipProgramVerdict, String> {
    let file_name = "01_settlement_engine.gift";
    let bundle = build_and_package_wire_bundle(
        "flagship_settlement_engine",
        file_name,
        SETTLEMENT_ENGINE_GIFT,
    )
    .map_err(|diags| format_diags(file_name, &diags))?;

    let wire_ok = bundle.roundtrip_verified && bundle.verify_roundtrip();
    if !wire_ok {
        return Err(format!("{file_name}: binary wire bundle roundtrip failed"));
    }

    let audit = audit_emitted_rust_artifact(&bundle.build_output.rust_artifact, false);
    if audit.quality_score_bps != PERFECT_QUALITY_BPS || !audit.violations.is_empty() {
        return Err(format!(
            "{file_name}: quality audit scored {} bps (violations: {:?})",
            audit.quality_score_bps, audit.violations
        ));
    }

    let vm_run = spine_run_source(file_name, SETTLEMENT_ENGINE_GIFT, "main")
        .map_err(|diags| format_diags(file_name, &diags))?;
    if vm_run.fuel_used > vm_run.wcf_upper {
        return Err(format!(
            "{file_name}: VM fuel {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }
    let vm_int = extract_vm_int(file_name, &vm_run.value)?;
    if vm_int != EXPECTED_SETTLEMENT_ENGINE_VM {
        return Err(format!(
            "{file_name}: expected VM main() == {EXPECTED_SETTLEMENT_ENGINE_VM}, got {vm_int}"
        ));
    }

    let mut stages_passed = bundle.build_output.check_report.stages_passed.clone();
    stages_passed.push(STAGE_WIRE_BUNDLE.to_string());
    stages_passed.push(STAGE_6_VM.to_string());

    Ok(FlagshipProgramVerdict {
        file_name: file_name.to_string(),
        stages_passed,
        quality_score_bps: audit.quality_score_bps,
        vm_result: Some(vm_int),
        wall2_designs_verified: bundle.build_output.check_report.wall2_designs_verified,
        dst_transitions_verified: 0,
        wire_bundle_roundtrip_ok: wire_ok,
    })
}

/// Verifies `02_verified_escrow_design.gift`: Stages 0–5 with live Wall 2 `GFC1`
/// conservation proof for `EscrowVault`, `10,000 bps` quality audit
/// (`#[repr(C)]` single-writer layout), 5,000-step (`100 × 50`) `SplitMix64` DST
/// simulation, wire bundle roundtrip, and Stage 6B `gift-vm` execution.
pub fn verify_verified_escrow_design() -> Result<FlagshipProgramVerdict, String> {
    let file_name = "02_verified_escrow_design.gift";
    let bundle = build_and_package_wire_bundle(
        "flagship_verified_escrow",
        file_name,
        VERIFIED_ESCROW_DESIGN_GIFT,
    )
    .map_err(|diags| format_diags(file_name, &diags))?;

    let wall2_designs = bundle.build_output.check_report.wall2_designs_verified;
    if wall2_designs < 1 {
        return Err(format!(
            "{file_name}: expected >= 1 Wall 2 verified design (`EscrowVault`), got {wall2_designs}"
        ));
    }

    let wire_ok = bundle.roundtrip_verified && bundle.verify_roundtrip();
    if !wire_ok {
        return Err(format!("{file_name}: binary wire bundle roundtrip failed"));
    }

    let audit = audit_emitted_rust_artifact(&bundle.build_output.rust_artifact, true);
    if audit.quality_score_bps != PERFECT_QUALITY_BPS
        || !audit.cache_line_aligned_designs
        || !audit.violations.is_empty()
    {
        return Err(format!(
            "{file_name}: quality audit scored {} bps (align64={}, violations={:?})",
            audit.quality_score_bps, audit.cache_line_aligned_designs, audit.violations
        ));
    }

    let dst = verify_and_simulate_design_spine(
        file_name,
        VERIFIED_ESCROW_DESIGN_GIFT,
        FLAGSHIP_DST_SEEDS,
        FLAGSHIP_DST_STEPS_PER_SEED,
    )
    .map_err(|diags| format_diags(file_name, &diags))?;
    let expected_steps = FLAGSHIP_DST_SEEDS.saturating_mul(FLAGSHIP_DST_STEPS_PER_SEED);
    if !dst.all_invariants_held || dst.total_transitions_executed != expected_steps {
        return Err(format!(
            "{file_name}: DST failed (held={}, transitions={}, summary={})",
            dst.all_invariants_held, dst.total_transitions_executed, dst.dst_summary
        ));
    }

    let vm_run = spine_run_source(file_name, VERIFIED_ESCROW_DESIGN_GIFT, "main")
        .map_err(|diags| format_diags(file_name, &diags))?;
    if vm_run.fuel_used > vm_run.wcf_upper {
        return Err(format!(
            "{file_name}: VM fuel {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }
    let vm_int = extract_vm_int(file_name, &vm_run.value)?;
    if vm_int != EXPECTED_VERIFIED_ESCROW_VM {
        return Err(format!(
            "{file_name}: expected VM main() == {EXPECTED_VERIFIED_ESCROW_VM}, got {vm_int}"
        ));
    }

    let mut stages_passed = bundle.build_output.check_report.stages_passed.clone();
    stages_passed.push(STAGE_DESIGN_DST.to_string());
    stages_passed.push(STAGE_WIRE_BUNDLE.to_string());
    stages_passed.push(STAGE_6_VM.to_string());

    Ok(FlagshipProgramVerdict {
        file_name: file_name.to_string(),
        stages_passed,
        quality_score_bps: audit.quality_score_bps,
        vm_result: Some(vm_int),
        wall2_designs_verified: wall2_designs,
        dst_transitions_verified: dst.total_transitions_executed,
        wire_bundle_roundtrip_ok: wire_ok,
    })
}

/// Verifies `03_effectful_audit_pipeline.gift`: Stages 0–5 (`with Audit` effect rows),
/// static evidence-passing Rust-0 emission (`10,000 bps` audit, zero `dyn`),
/// `GFTSPAN1`/`GFI1`/`GFC1` wire bundle roundtrip, and Stage 6B pure-VM effect
/// containment (`E-VM-EFFECTFUL-ENTRY`).
pub fn verify_effectful_audit_pipeline() -> Result<FlagshipProgramVerdict, String> {
    let file_name = "03_effectful_audit_pipeline.gift";
    let bundle = build_and_package_wire_bundle(
        "flagship_effectful_audit",
        file_name,
        EFFECTFUL_AUDIT_PIPELINE_GIFT,
    )
    .map_err(|diags| format_diags(file_name, &diags))?;

    let wire_ok = bundle.roundtrip_verified && bundle.verify_roundtrip();
    if !wire_ok {
        return Err(format!("{file_name}: binary wire bundle roundtrip failed"));
    }

    let audit = audit_emitted_rust_artifact(&bundle.build_output.rust_artifact, false);
    if audit.quality_score_bps != PERFECT_QUALITY_BPS
        || !audit.zero_dyn_dispatch
        || !audit.violations.is_empty()
    {
        return Err(format!(
            "{file_name}: quality audit scored {} bps (zero_dyn={}, violations={:?})",
            audit.quality_score_bps, audit.zero_dyn_dispatch, audit.violations
        ));
    }

    // `main()` declares `with Audit`, so pure `gift-vm` execution must reject it
    // with `E-VM-EFFECTFUL-ENTRY` rather than silently dropping the effect.
    match spine_run_source(file_name, EFFECTFUL_AUDIT_PIPELINE_GIFT, "main") {
        Ok(unexpected) => {
            return Err(format!(
                "{file_name}: effectful main() unexpectedly ran on pure VM: {:?}",
                unexpected.value
            ));
        }
        Err(diags) => {
            let has_effectful_entry = diags
                .iter()
                .any(|d| d.message.contains(ERR_E_VM_EFFECTFUL_ENTRY));
            if !has_effectful_entry {
                return Err(format!(
                    "{file_name}: expected E-VM-EFFECTFUL-ENTRY from pure VM, got: {}",
                    format_diags(file_name, &diags)
                ));
            }
        }
    }

    // Also verify deterministic effectful VM execution via an explicitly registered handler,
    // recording all 3 `Audit.log` invocations and returning the deterministic checksum.
    let _ = verify_effectful_audit_pipeline_with_handler_table()?;

    let mut stages_passed = bundle.build_output.check_report.stages_passed.clone();
    stages_passed.push(STAGE_WIRE_BUNDLE.to_string());
    stages_passed.push(STAGE_6_VM_CONTAINMENT.to_string());

    Ok(FlagshipProgramVerdict {
        file_name: file_name.to_string(),
        stages_passed,
        quality_score_bps: audit.quality_score_bps,
        vm_result: None,
        wall2_designs_verified: bundle.build_output.check_report.wall2_designs_verified,
        dst_transitions_verified: 0,
        wire_bundle_roundtrip_ok: wire_ok,
    })
}

/// Verifies `03_effectful_audit_pipeline.gift` executes deterministically on `gift-vm`
/// with a registered simulation handler, recording 3 `Audit.log` trace entries and
/// returning `(checksum, trace_len)`.
pub fn verify_effectful_audit_pipeline_with_handler_table() -> Result<(i128, usize), String> {
    let file_name = "03_effectful_audit_pipeline.gift";
    let program = gift_v1_frontend::parse(EFFECTFUL_AUDIT_PIPELINE_GIFT).map_err(|diag| {
        format!(
            "{file_name}: parse failed ({}): {}",
            diag.code, diag.message
        )
    })?;

    let mut table = EffectHandlerTable::default();
    table.register("Audit", "log", VmVal::Int(17));
    let vm_run = run_program_on_vm_with_effects(&program, "main", None, &mut table)
        .map_err(|err| format!("{file_name}: effectful VM execution failed: {err}"))?;

    if vm_run.fuel_used > vm_run.wcf_upper {
        return Err(format!(
            "{file_name}: effectful VM fuel {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }

    let vm_int = extract_vm_int(file_name, &vm_run.value)?;
    if vm_int != EXPECTED_EFFECTFUL_AUDIT_VM {
        return Err(format!(
            "{file_name}: expected effectful VM main() == {EXPECTED_EFFECTFUL_AUDIT_VM}, got {vm_int}"
        ));
    }

    if table.trace.len() != EXPECTED_EFFECTFUL_AUDIT_TRACE_LEN {
        return Err(format!(
            "{file_name}: expected {EXPECTED_EFFECTFUL_AUDIT_TRACE_LEN} Audit.log trace entries, got {}",
            table.trace.len()
        ));
    }

    for (idx, entry) in table.trace.iter().enumerate() {
        if entry.effect != "Audit" || entry.op != "log" {
            return Err(format!(
                "{file_name}: trace[{idx}] expected Audit.log, got {}.{}",
                entry.effect, entry.op
            ));
        }
    }

    Ok((vm_int, table.trace.len()))
}

/// Verifies the ergonomic Gift v1.0 surface-syntax showcase (`|>`, `|v|`,
/// or-patterns, `.Variant` shorthand, and record spreads) end-to-end through
/// Stage 0 desugaring, Stages 1–6A (`10,000 bps` audit), wire bundle roundtrip,
/// and Stage 6B `gift-vm` execution.
pub fn verify_ergonomic_pipeline_showcase() -> Result<FlagshipProgramVerdict, String> {
    let file_name = "ergonomic_pipeline_showcase.gift";
    let desugared = desugar_surface_gift(ERGONOMIC_PIPELINE_SHOWCASE_GIFT)
        .map_err(|err| format!("{file_name}: Stage 0 desugaring failed: {err}"))?;
    if desugared.pipes_rewritten < 1
        || desugared.closures_inlined < 1
        || desugared.or_patterns_expanded < 1
        || desugared.dot_variants_resolved < 1
        || desugared.record_spreads_expanded < 1
    {
        return Err(format!(
            "{file_name}: Stage 0 desugarer did not exercise all ergonomic features: {desugared:?}"
        ));
    }

    let bundle = build_and_package_wire_bundle(
        "flagship_ergonomic_showcase",
        file_name,
        ERGONOMIC_PIPELINE_SHOWCASE_GIFT,
    )
    .map_err(|diags| format_diags(file_name, &diags))?;

    let wire_ok = bundle.roundtrip_verified && bundle.verify_roundtrip();
    if !wire_ok {
        return Err(format!("{file_name}: binary wire bundle roundtrip failed"));
    }

    let audit = audit_emitted_rust_artifact(&bundle.build_output.rust_artifact, false);
    if audit.quality_score_bps != PERFECT_QUALITY_BPS || !audit.violations.is_empty() {
        return Err(format!(
            "{file_name}: quality audit scored {} bps (violations: {:?})",
            audit.quality_score_bps, audit.violations
        ));
    }

    let vm_run = spine_run_source(file_name, ERGONOMIC_PIPELINE_SHOWCASE_GIFT, "main")
        .map_err(|diags| format_diags(file_name, &diags))?;
    if vm_run.fuel_used > vm_run.wcf_upper {
        return Err(format!(
            "{file_name}: VM fuel {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }
    let vm_int = extract_vm_int(file_name, &vm_run.value)?;
    if vm_int != EXPECTED_ERGONOMIC_SHOWCASE_VM {
        return Err(format!(
            "{file_name}: expected VM main() == {EXPECTED_ERGONOMIC_SHOWCASE_VM}, got {vm_int}"
        ));
    }

    let mut stages_passed =
        Vec::with_capacity(bundle.build_output.check_report.stages_passed.len() + 3);
    stages_passed.push(STAGE_0_DESUGAR.to_string());
    stages_passed.extend(bundle.build_output.check_report.stages_passed.clone());
    stages_passed.push(STAGE_WIRE_BUNDLE.to_string());
    stages_passed.push(STAGE_6_VM.to_string());

    Ok(FlagshipProgramVerdict {
        file_name: file_name.to_string(),
        stages_passed,
        quality_score_bps: audit.quality_score_bps,
        vm_result: Some(vm_int),
        wall2_designs_verified: bundle.build_output.check_report.wall2_designs_verified,
        dst_transitions_verified: 0,
        wire_bundle_roundtrip_ok: wire_ok,
    })
}

/// Verifies `04_adversarial_negatives.gift` both as a combined fixture and across
/// each independent negative block extracted from the file, confirming 100%
/// proof-grade diagnostic rejection with exact spans, derivation chains, and fix-its.
pub fn verify_adversarial_negatives() -> Result<usize, String> {
    let mut rejected_count = 0usize;

    // Block 0: Full combined `04_adversarial_negatives.gift` fixture.
    assert_proof_grade_rejection(
        "04_adversarial_negatives.gift",
        ADVERSARIAL_NEGATIVES_GIFT,
        ERR_PREFIX_E_EFF,
        false,
    )?;
    rejected_count += 1;

    // Extract shared declarations and independent negative function blocks directly
    // from `ADVERSARIAL_NEGATIVES_GIFT` so every check is grounded in the fixture.
    let order_phase_decl = {
        let mut collected = Vec::new();
        let mut in_enum = false;
        for line in ADVERSARIAL_NEGATIVES_GIFT.lines() {
            if !in_enum {
                if line.contains("type OrderPhase =") {
                    in_enum = true;
                    collected.push(line);
                }
            } else if line.trim_start().starts_with('|') {
                collected.push(line);
            } else {
                break;
            }
        }
        if collected.is_empty() {
            return Err("fixture missing expected `type OrderPhase =`".to_string());
        }
        collected.join("\n")
    };
    let audit_effect_block = extract_brace_block(ADVERSARIAL_NEGATIVES_GIFT, "port Audit")
        .or_else(|_| extract_brace_block(ADVERSARIAL_NEGATIVES_GIFT, "effect Audit"))?;
    let case1_fn = extract_brace_block(ADVERSARIAL_NEGATIVES_GIFT, "fn missing_settled_arm")?;
    let case2_fn = extract_brace_block(ADVERSARIAL_NEGATIVES_GIFT, "fn pure_audit_leak")?;
    let sink_fn = extract_brace_block(ADVERSARIAL_NEGATIVES_GIFT, "fn effectful_sink")?;

    // Block 1: Non-exhaustive `match` on `OrderPhase` (omits `OrderPhase.Settled`).
    let case1_src = format!("module tests.neg_case_1;\n{order_phase_decl}\n{case1_fn}\n");
    assert_proof_grade_rejection(
        "04_adversarial_negatives.gift#case1_non_exhaustive",
        &case1_src,
        ERR_E_PAT_NON_EXHAUSTIVE,
        true,
    )?;
    rejected_count += 1;

    // Block 2: Pure function directly performing undeclared `Audit.log`.
    let case2_src = format!("module tests.neg_case_2;\n{audit_effect_block}\n{case2_fn}\n");
    assert_proof_grade_rejection(
        "04_adversarial_negatives.gift#case2_pure_perform",
        &case2_src,
        ERR_PREFIX_E_EFF,
        false,
    )?;
    rejected_count += 1;

    // Block 3: Pure `main` calling `effectful_sink` without `with Audit`.
    let case3_src = format!(
        "module tests.neg_case_3;\n{audit_effect_block}\n{sink_fn}\nfn main() -> Int {{\n    return effectful_sink(403);\n}}\n"
    );
    assert_proof_grade_rejection(
        "04_adversarial_negatives.gift#case3_pure_calls_effectful",
        &case3_src,
        ERR_PREFIX_E_EFF,
        false,
    )?;
    rejected_count += 1;

    // Block 4: Lexer-level `@` attribute rejection (`E-SYN-NO-AT-ATTR`) from the
    // commented `@inline` line in `04_adversarial_negatives.gift`.
    if !ADVERSARIAL_NEGATIVES_GIFT.contains("//   @inline") {
        return Err(
            "04_adversarial_negatives.gift: expected commented `//   @inline` marker".to_string(),
        );
    }
    let case4_src = ADVERSARIAL_NEGATIVES_GIFT.replacen("//   @inline", "@inline", 1);
    assert_proof_grade_rejection(
        "04_adversarial_negatives.gift#case4_at_attribute",
        &case4_src,
        ERR_E_SYN_NO_AT_ATTR,
        false,
    )?;
    rejected_count += 1;

    Ok(rejected_count)
}

fn assert_proof_grade_rejection(
    file_label: &str,
    source: &str,
    expected_code_prefix: &str,
    require_witness: bool,
) -> Result<(), String> {
    let diags = match spine_check_source(file_label, source) {
        Ok(rep) => {
            return Err(format!(
                "{file_label}: expected diagnostic rejection ({expected_code_prefix}*), but check passed: {rep:?}"
            ));
        }
        Err(diags) => diags,
    };

    if diags.is_empty() {
        return Err(format!("{file_label}: rejected with empty diagnostic list"));
    }

    let mut matched_code = false;
    let mut matched_witness = !require_witness;

    for diag in &diags {
        if diag.code.is_empty() {
            return Err(format!("{file_label}: diagnostic missing error code"));
        }
        if diag.line == 0 || diag.col == 0 {
            return Err(format!(
                "{file_label}: diagnostic `{}` has invalid span {}:{}",
                diag.code, diag.line, diag.col
            ));
        }
        if diag.derivation.is_empty() {
            return Err(format!(
                "{file_label}: diagnostic `{}` missing derivation chain",
                diag.code
            ));
        }
        if diag.fix_hint.trim().is_empty() {
            return Err(format!(
                "{file_label}: diagnostic `{}` missing fix-it hint",
                diag.code
            ));
        }
        let rendered = diag.render_human();
        if !rendered.contains("error[")
            || !rendered.contains("derivation:")
            || !rendered.contains("fix:")
        {
            return Err(format!(
                "{file_label}: diagnostic `{}` human rendering missing proof-grade sections:\n{rendered}",
                diag.code
            ));
        }
        if diag.code.starts_with(expected_code_prefix) {
            matched_code = true;
            if diag.witness.is_some() {
                matched_witness = true;
            }
        }
    }

    if !matched_code {
        return Err(format!(
            "{file_label}: expected error code prefix `{expected_code_prefix}`, got: {}",
            format_diags(file_label, &diags)
        ));
    }
    if !matched_witness {
        return Err(format!(
            "{file_label}: expected counterexample witness for `{expected_code_prefix}`, got none"
        ));
    }

    Ok(())
}

fn extract_brace_block(source: &str, header_prefix: &str) -> Result<String, String> {
    let lines: Vec<&str> = source.lines().collect();
    let start_idx = lines
        .iter()
        .position(|line| line.trim_start().starts_with(header_prefix))
        .ok_or_else(|| format!("fixture missing expected block `{header_prefix}`"))?;

    let mut depth = 0isize;
    let mut saw_open = false;
    let mut out = Vec::new();

    for line in &lines[start_idx..] {
        out.push(*line);
        for ch in line.chars() {
            match ch {
                '{' => {
                    depth += 1;
                    saw_open = true;
                }
                '}' => {
                    depth -= 1;
                }
                _ => {}
            }
        }
        if saw_open && depth == 0 {
            return Ok(out.join("\n"));
        }
    }

    Err(format!(
        "fixture block `{header_prefix}` has unbalanced braces"
    ))
}

fn extract_vm_int(file_name: &str, value: &VmVal) -> Result<i128, String> {
    match value {
        VmVal::Int(n) => Ok(*n),
        other => Err(format!(
            "{file_name}: expected VmVal::Int from main(), got {other:?}"
        )),
    }
}

fn format_diags(file_name: &str, diags: &[UnifiedDiagnostic]) -> String {
    let rendered: Vec<String> = diags
        .iter()
        .map(|d| d.render_human().trim().to_string())
        .collect();
    format!("{file_name} diagnostics:\n{}", rendered.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flagship_01_settlement_engine_passes_full_spine_and_vm() {
        let verdict = verify_settlement_engine()
            .expect("01_settlement_engine.gift must pass Stages 0-6, 10,000 bps audit, wire roundtrip, and VM");

        assert_eq!(verdict.file_name, "01_settlement_engine.gift");
        assert_eq!(verdict.quality_score_bps, PERFECT_QUALITY_BPS);
        assert_eq!(verdict.vm_result, Some(EXPECTED_SETTLEMENT_ENGINE_VM));
        assert!(verdict.wire_bundle_roundtrip_ok);
        assert!(verdict.stages_passed.iter().any(|s| s == STAGE_6_VM));
        assert!(verdict.stages_passed.iter().any(|s| s == STAGE_WIRE_BUNDLE));
    }

    #[test]
    fn flagship_02_verified_escrow_design_fast_smoke_wall2_dst_and_vm() {
        let file_name = "02_verified_escrow_design.gift";
        let bundle = build_and_package_wire_bundle(
            "flagship_verified_escrow_smoke",
            file_name,
            VERIFIED_ESCROW_DESIGN_GIFT,
        )
        .expect("02_verified_escrow_design.gift must compile and package wire bundle");
        assert!(bundle.build_output.check_report.wall2_designs_verified >= 1);
        assert!(bundle.roundtrip_verified && bundle.verify_roundtrip());

        let audit = audit_emitted_rust_artifact(&bundle.build_output.rust_artifact, true);
        assert_eq!(audit.quality_score_bps, PERFECT_QUALITY_BPS);
        assert!(audit.cache_line_aligned_designs);
        assert!(audit.violations.is_empty());

        let dst = verify_and_simulate_design_spine(file_name, VERIFIED_ESCROW_DESIGN_GIFT, 4, 10)
            .expect("4-seed fast smoke DST must pass");
        assert!(dst.all_invariants_held);
        assert_eq!(dst.total_transitions_executed, 40);

        let vm_run = spine_run_source(file_name, VERIFIED_ESCROW_DESIGN_GIFT, "main")
            .expect("02_verified_escrow_design.gift must execute on gift-vm");
        assert!(vm_run.fuel_used <= vm_run.wcf_upper);
        assert_eq!(vm_run.value, VmVal::Int(EXPECTED_VERIFIED_ESCROW_VM));
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn flagship_02_verified_escrow_design_passes_wall2_dst_and_vm() {
        let verdict = verify_verified_escrow_design()
            .expect("02_verified_escrow_design.gift must pass Wall 2, 10,000 bps audit, 5,000-step DST, and VM");

        assert_eq!(verdict.file_name, "02_verified_escrow_design.gift");
        assert_eq!(verdict.quality_score_bps, PERFECT_QUALITY_BPS);
        assert_eq!(verdict.wall2_designs_verified, 1);
        assert_eq!(verdict.dst_transitions_verified, 5_000);
        assert_eq!(verdict.vm_result, Some(EXPECTED_VERIFIED_ESCROW_VM));
        assert!(verdict.wire_bundle_roundtrip_ok);
        assert!(verdict.stages_passed.iter().any(|s| s == STAGE_DESIGN_DST));
    }

    #[test]
    fn flagship_03_effectful_audit_pipeline_passes_static_evidence_and_vm_containment() {
        let verdict = verify_effectful_audit_pipeline()
            .expect("03_effectful_audit_pipeline.gift must pass static evidence-passing codegen and VM containment");

        assert_eq!(verdict.file_name, "03_effectful_audit_pipeline.gift");
        assert_eq!(verdict.quality_score_bps, PERFECT_QUALITY_BPS);
        assert_eq!(verdict.vm_result, None);
        assert!(verdict.wire_bundle_roundtrip_ok);
        assert!(
            verdict
                .stages_passed
                .iter()
                .any(|s| s == STAGE_6_VM_CONTAINMENT)
        );
    }

    #[test]
    fn flagship_03_effectful_audit_pipeline_executes_deterministically_with_handler_table() {
        let (checksum, trace_len) = verify_effectful_audit_pipeline_with_handler_table()
            .expect("03_effectful_audit_pipeline.gift must execute with the registered handler");

        assert_eq!(checksum, EXPECTED_EFFECTFUL_AUDIT_VM);
        assert_eq!(trace_len, EXPECTED_EFFECTFUL_AUDIT_TRACE_LEN);
    }

    #[test]
    fn flagship_04_adversarial_negatives_rejects_all_blocks_with_proof_grade_diagnostics() {
        let rejected = verify_adversarial_negatives()
            .expect("04_adversarial_negatives.gift must reject every negative block with proof-grade diagnostics");
        assert_eq!(rejected, 5);
    }

    #[test]
    fn ergonomic_v1_0_showcase_passes_stage0_through_stage6_and_vm() {
        let verdict = verify_ergonomic_pipeline_showcase()
            .expect("ergonomic v1.0 showcase must pass Stage 0 desugaring through Stage 6 VM");

        assert_eq!(verdict.quality_score_bps, PERFECT_QUALITY_BPS);
        assert_eq!(verdict.vm_result, Some(EXPECTED_ERGONOMIC_SHOWCASE_VM));
        assert!(verdict.wire_bundle_roundtrip_ok);
        assert!(verdict.stages_passed.iter().any(|s| s == STAGE_0_DESUGAR));
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn run_spine_flagship_self_host_suite_passes_all_flagships_deterministically() {
        let first = run_spine_flagship_self_host_suite()
            .expect("flagship self-host suite must pass all positive and negative checks");
        let second = run_spine_flagship_self_host_suite()
            .expect("repeated flagship self-host suite run must succeed");

        assert!(first.all_passed);
        assert_eq!(first.positive_programs.len(), 4);
        assert_eq!(first.negative_blocks_rejected, 5);
        assert_eq!(first, second);
    }
}
