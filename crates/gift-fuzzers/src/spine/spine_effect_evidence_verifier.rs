// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! End-to-End Formal Verification & Static Evidence-Passing Audit for Gift v1.0
//! Algebraic Effect Rows across the 6-Stage Single Spine.
//!
//! Verifies that algebraic effect rows declared in `.gift` source
//! (`fn f(...) -> T with E1, E2`) satisfy all three spine guarantees:
//!
//!   **Stage 3 THIR Effect-Row Soundness (`effect_row_solver` / `spine_stage3_thir`)**:
//!    Every pure function is statically prevented from calling effectful callees or
//!    performing effects (`E-EFF-PURE-VIOLATION` with full call-graph witness chain),
//!    and every effectful caller's declared row must contain the union of all direct
//!    and transitive callee effects (`E-EFF-CONTAINMENT`).
//!
//!   **Stage 6A Zero-Cost Static Evidence Passing (`spine_stage6_rust0` -> `rust0_master_backend`)**:
//!    Every declared effect is lowered to a dedicated Rust 2024 trait (`pub trait <Eff>Effect`),
//!    every effectful function is lowered to a monomorphized generic signature carrying
//!    `eff: &mut E` (or `eff: &mut __Eff`) bounded by every required effect trait, pure
//!    functions incur zero evidence-passing overhead, and emitted `lib.rs` contains zero
//!    `dyn` trait objects or dynamic dispatch.
//!
//!   **Stage 6B Deterministic Capability Accounting (`spine_stage6_vm`)**:
//!    Pure entry points execute deterministically within their static `wcf_upper` fuel bound,
//!    while effectful entry points are explicitly gated with `E-VM-EFFECTFUL-ENTRY`.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Exhaustive AST traversal with zero silent `_ =>` catchalls

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::combinatorial_fuzzer::{LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::effect_row_solver::{EffectRow, lower_to_static_evidence, unify_effect_rows};
use gift_v1_frontend::spine_driver::{
    STAGE_3, STAGE_6_RUST0, UnifiedDiagnostic, spine_build_source, spine_check_source,
    spine_run_source,
};
use gift_v1_frontend::vm_full_compiler::VmVal;
use gift_v1_frontend::{Block, Expr, FnDecl, Program, Stmt};
const ERR_E_EFF_DYN_DISPATCH_FORBIDDEN: &str = "E-EFF-DYN-DISPATCH-FORBIDDEN";
const ERR_E_EFF_MISSING_FN: &str = "E-EFF-MISSING-FN";
const ERR_E_EFF_MISSING_TRAIT: &str = "E-EFF-MISSING-TRAIT";
const ERR_E_EFF_PURE_OVERHEAD: &str = "E-EFF-PURE-OVERHEAD";
const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
const ERR_E_EFF_STATIC_EVIDENCE_MISSING: &str = "E-EFF-STATIC-EVIDENCE-MISSING";
const ERR_E_EFF_UNHANDLED: &str = "E-EFF-UNHANDLED";
const ERR_E_VM_EFFECTFUL_ENTRY: &str = "E-VM-EFFECTFUL-ENTRY";

/// Process-local monotonic counter for collision-free temp directories during
/// concurrent live `rustc` effectful differential batch runs.
static EFFECT_LIVE_DIFF_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Audit Report & Entry Points
// ============================================================================

/// Structured end-to-end audit report for algebraic effect rows and static
/// evidence-passing codegen across the 6-stage single spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectEvidenceAuditReport {
    /// Sorted list of pure functions (zero declared effects, zero evidence args).
    pub pure_functions: Vec<String>,
    /// Deterministic map of effectful function name -> sorted declared effect names.
    pub effectful_functions: BTreeMap<String, Vec<String>>,
    /// Sorted list of Rust 2024 static evidence traits emitted in `lib.rs`.
    pub emitted_effect_traits: Vec<String>,
    /// Number of effectful function signatures verified to carry static generic evidence bounds.
    pub static_evidence_signatures_verified: usize,
    /// `true` iff emitted `lib.rs` contains zero `dyn` trait objects / dynamic dispatch.
    pub zero_dyn_dispatch_verified: bool,
    /// `true` iff independent transitive call-graph effect containment holds for all functions.
    pub call_graph_sound: bool,
}

/// Compiles `source` through Stages 1–6A (`spine_build_source`), independently
/// verifies transitive call-graph effect inclusion against `FnDecl.effects` via
/// [`gift_v1_frontend::effect_row_solver`], and audits `build_output.rust_artifact.lib_rs`
/// for static monomorphized evidence-passing traits, generic `eff: &mut E`
/// bounds, and zero `dyn` dispatch.
pub fn verify_effect_evidence_pipeline(
    crate_name: &str,
    file_name: &str,
    source: &str,
) -> Result<EffectEvidenceAuditReport, Vec<UnifiedDiagnostic>> {
    // 1. Run full Stages 1–6A single spine (includes Stage 3 THIR effect-row checking
    //    and Stage 6A Rust-0 static evidence-passing codegen).
    let build_output = spine_build_source(crate_name, file_name, source)?;
    let lib_rs = &build_output.rust_artifact.lib_rs;

    // 2. Desugar (matching Stage 0 in spine_driver) and parse AST to inspect `FnDecl.effects`.
    let canonical_source = match gift_v1_frontend::surface_desugarer::desugar_surface_gift(source) {
        Ok(rep) => rep.canonical_source,
        Err(_) => source.to_owned(),
    };
    let program = gift_v1_frontend::parse(&canonical_source).map_err(|diag| {
        vec![UnifiedDiagnostic {
            code: diag.code,
            stage: STAGE_3.to_owned(),
            file: file_name.to_owned(),
            line: diag.span.line.max(1),
            col: diag.span.col.max(1),
            message: diag.message,
            derivation: vec!["Re-parsing canonical source for effect-evidence audit".to_owned()],
            witness: None,
            fix_hint: "Ensure the .gift source parses cleanly before auditing effect evidence."
                .to_owned(),
        }]
    })?;

    // 3. Classify pure vs effectful functions deterministically.
    let mut pure_functions: Vec<String> = Vec::new();
    let mut effectful_functions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut all_declared_effects: BTreeSet<String> = BTreeSet::new();

    for func in &program.functions {
        if func.effects.is_empty() {
            pure_functions.push(func.name.clone());
        } else {
            let eff_list: Vec<String> = func.effects.iter().cloned().collect();
            for eff in &eff_list {
                all_declared_effects.insert(eff.clone());
            }
            effectful_functions.insert(func.name.clone(), eff_list);
        }
    }
    pure_functions.sort();

    // 4. Independent transitive call-graph effect inclusion audit via `effect_row_solver`.
    let mut audit_diags: Vec<UnifiedDiagnostic> = Vec::new();
    let call_graph_sound =
        verify_call_graph_effect_inclusion(&program, file_name, &mut audit_diags);

    // 5. Audit emitted Rust 2024 static evidence traits in `lib_rs`.
    let emitted_effect_traits = extract_emitted_effect_traits(lib_rs);
    let emitted_trait_set: BTreeSet<&str> =
        emitted_effect_traits.iter().map(String::as_str).collect();

    for eff in &all_declared_effects {
        let expected_trait = expected_effect_trait_name(eff);
        if !emitted_trait_set.contains(expected_trait.as_str()) {
            audit_diags.push(UnifiedDiagnostic {
                code: ERR_E_EFF_MISSING_TRAIT.to_owned(),
                stage: STAGE_6_RUST0.to_owned(),
                file: file_name.to_owned(),
                line: 1,
                col: 1,
                message: format!(
                    "declared effect `{eff}` is missing generated static trait `pub trait {expected_trait}` in emitted lib.rs"
                ),
                derivation: vec![
                    format!("effect `{eff}` declared in .gift program"),
                    format!("expected static Rust trait `pub trait {expected_trait}` in Stage 6A output"),
                ],
                witness: Some(expected_trait.clone()),
                fix_hint: format!(
                    "Ensure rust0_master_backend emits `pub trait {expected_trait}` for effect `{eff}`."
                ),
            });
        }
    }

    // 6. Audit every effectful function signature for static generic evidence passing
    //    and every pure function for zero evidence overhead.
    let mut static_evidence_signatures_verified: usize = 0;

    for func in &program.functions {
        let declared_row = if func.effects.is_empty() {
            EffectRow::pure()
        } else {
            EffectRow::closed(func.effects.iter().cloned())
        };

        // Cross-check with `effect_row_solver::lower_to_static_evidence` (zero dyn / zero Box).
        let lowered = lower_to_static_evidence(&func.name, &declared_row);
        let rendered_ref = lowered.render_rust_signature(&func.name, "", "");
        if rendered_ref.contains("dyn ") || rendered_ref.contains("Box<") {
            audit_diags.push(UnifiedDiagnostic {
                code: ERR_E_EFF_DYN_DISPATCH_FORBIDDEN.to_owned(),
                stage: STAGE_3.to_owned(),
                file: file_name.to_owned(),
                line: func.span.line.max(1),
                col: func.span.col.max(1),
                message: format!(
                    "effect_row_solver produced dynamic/boxed evidence for `{}`: `{rendered_ref}`",
                    func.name
                ),
                derivation: vec![format!(
                    "lower_to_static_evidence(`{}`) for row {declared_row}",
                    func.name
                )],
                witness: Some(rendered_ref),
                fix_hint: "Lower concrete effects strictly to monomorphized static generics."
                    .to_owned(),
            });
        }

        match find_emitted_fn_signature(lib_rs, &func.name) {
            Some(sig) => {
                if func.effects.is_empty() {
                    if has_evidence_param(&sig) {
                        audit_diags.push(UnifiedDiagnostic {
                            code: ERR_E_EFF_PURE_OVERHEAD.to_owned(),
                            stage: STAGE_6_RUST0.to_owned(),
                            file: file_name.to_owned(),
                            line: func.span.line.max(1),
                            col: func.span.col.max(1),
                            message: format!(
                                "pure function `{}` unexpectedly carries an evidence parameter in emitted Rust: `{sig}`",
                                func.name
                            ),
                            derivation: vec![
                                format!("function `{}` is declared pure (`{{}}`)", func.name),
                                format!("emitted signature: {sig}"),
                            ],
                            witness: Some(sig),
                            fix_hint: "Pure functions must lower with zero evidence-passing parameters."
                                .to_owned(),
                        });
                    }
                } else {
                    let expected_traits: Vec<String> = func
                        .effects
                        .iter()
                        .map(|e| expected_effect_trait_name(e))
                        .collect();
                    let has_param = has_evidence_param(&sig);
                    let has_generic_bounds = has_static_evidence_bounds(&sig, &expected_traits);
                    let no_dyn_in_sig = !line_contains_dyn_dispatch(&sig);

                    if has_param && has_generic_bounds && no_dyn_in_sig {
                        static_evidence_signatures_verified += 1;
                    } else {
                        audit_diags.push(UnifiedDiagnostic {
                            code: ERR_E_EFF_STATIC_EVIDENCE_MISSING.to_owned(),
                            stage: STAGE_6_RUST0.to_owned(),
                            file: file_name.to_owned(),
                            line: func.span.line.max(1),
                            col: func.span.col.max(1),
                            message: format!(
                                "effectful function `{}` failed static evidence-passing signature check: `{sig}`",
                                func.name
                            ),
                            derivation: vec![
                                format!("function `{}` declared effect row: {declared_row}", func.name),
                                format!("expected static trait bounds: {}", expected_traits.join(" + ")),
                                format!(
                                    "checks: has_evidence_param={has_param}, has_static_bounds={has_generic_bounds}, zero_dyn={no_dyn_in_sig}"
                                ),
                            ],
                            witness: Some(sig),
                            fix_hint: format!(
                                "Emit `pub fn {}<E: {}>(..., eff: &mut E)` with static trait bounds and zero `dyn`.",
                                func.name,
                                expected_traits.join(" + ")
                            ),
                        });
                    }
                }
            }
            None => {
                audit_diags.push(UnifiedDiagnostic {
                    code: ERR_E_EFF_MISSING_FN.to_owned(),
                    stage: STAGE_6_RUST0.to_owned(),
                    file: file_name.to_owned(),
                    line: func.span.line.max(1),
                    col: func.span.col.max(1),
                    message: format!(
                        "function `{}` not found in Stage 6A emitted lib.rs",
                        func.name
                    ),
                    derivation: vec![format!(
                        "searching emitted lib.rs for `pub fn {}`",
                        func.name
                    )],
                    witness: Some(func.name.clone()),
                    fix_hint: "Ensure Stage 6A lowers every function declared in the .gift module."
                        .to_owned(),
                });
            }
        }
    }

    // 7. Verify zero `dyn` trait-object dispatch anywhere in emitted `lib_rs`.
    let zero_dyn_dispatch_verified = verify_zero_dyn_dispatch(lib_rs);
    if !zero_dyn_dispatch_verified {
        audit_diags.push(UnifiedDiagnostic {
            code: ERR_E_EFF_DYN_DISPATCH_FORBIDDEN.to_owned(),
            stage: STAGE_6_RUST0.to_owned(),
            file: file_name.to_owned(),
            line: 1,
            col: 1,
            message: "emitted Stage 6A lib.rs contains forbidden `dyn` dynamic dispatch".to_owned(),
            derivation: vec![
                "scanning non-comment Rust 2024 lines in emitted lib.rs for `dyn` trait objects"
                    .to_owned(),
            ],
            witness: Some("dyn ".to_owned()),
            fix_hint: "Use static monomorphized generics `<E: Trait>` instead of `dyn Trait`."
                .to_owned(),
        });
    }

    if !audit_diags.is_empty() {
        return Err(audit_diags);
    }

    Ok(EffectEvidenceAuditReport {
        pure_functions,
        effectful_functions,
        emitted_effect_traits,
        static_evidence_signatures_verified,
        zero_dyn_dispatch_verified,
        call_graph_sound,
    })
}

/// Executes a comprehensive built-in battery of 14 positive and negative
/// multi-effect `.gift` scenarios through the 6-stage single spine, returning
/// the exact count of verified scenarios.
pub fn run_effect_row_soundness_suite() -> Result<usize, String> {
    let mut verified: usize = 0;

    // ------------------------------------------------------------------------
    // Scenario 1 (Positive): Pure-only arithmetic module + Stage 6B VM parity
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s1_pure;

            fn pure_add(a: Int, b: Int) -> Int {
                a +? b
            }

            fn main() -> Int {
                pure_add(20, 22)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s1", "s1.gift", src)
            .map_err(|d| format!("Scenario 1 failed: {}", render_diags(&d)))?;
        if rep.pure_functions != vec!["main".to_owned(), "pure_add".to_owned()]
            || !rep.effectful_functions.is_empty()
            || !rep.emitted_effect_traits.is_empty()
            || rep.static_evidence_signatures_verified != 0
            || !rep.zero_dyn_dispatch_verified
            || !rep.call_graph_sound
        {
            return Err(format!("Scenario 1 unexpected report: {rep:?}"));
        }
        let vm = spine_run_source("s1.gift", src, "main")
            .map_err(|d| format!("Scenario 1 VM failed: {}", render_diags(&d)))?;
        if vm.value != gift_v1_frontend::vm_full_compiler::VmVal::Int(42) || vm.fuel_used > vm.wcf_upper {
            return Err(format!("Scenario 1 VM mismatch: {vm:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 2 (Positive): Single-effect leaf function (`with Db`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s2_single;

            effect Db {
                fn query(id: Int) -> Int;
            }

            fn read_row(id: Int) -> Int with Db {
                Db.query(id)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s2", "s2.gift", src)
            .map_err(|d| format!("Scenario 2 failed: {}", render_diags(&d)))?;
        if rep.emitted_effect_traits != vec!["DbEffect".to_owned()]
            || rep.static_evidence_signatures_verified != 1
            || !rep.zero_dyn_dispatch_verified
            || !rep.call_graph_sound
        {
            return Err(format!("Scenario 2 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 3 (Positive): Multi-effect union (`with Db, Audit`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s3_multi;

            effect Db {
                fn query(id: Int) -> Int;
            }

            effect Audit {
                fn record(val: Int) -> Int;
            }

            fn charge(id: Int, amt: Int) -> Int with Db, Audit {
                let cur = Db.query(id);
                let next = cur +? amt;
                Audit.record(next)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s3", "s3.gift", src)
            .map_err(|d| format!("Scenario 3 failed: {}", render_diags(&d)))?;
        if rep.emitted_effect_traits != vec!["AuditEffect".to_owned(), "DbEffect".to_owned()]
            || rep.static_evidence_signatures_verified != 1
            || rep.effectful_functions.get("charge")
                != Some(&vec!["Audit".to_owned(), "Db".to_owned()])
            || !rep.zero_dyn_dispatch_verified
            || !rep.call_graph_sound
        {
            return Err(format!("Scenario 3 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 4 (Positive): Three-effect union (`with Db, Net, Clock`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s4_three;

            effect Db {
                fn load(k: Int) -> Int;
            }

            effect Net {
                fn send(v: Int) -> Int;
            }

            effect Clock {
                fn now(tz: Int) -> Int;
            }

            fn sync_order(k: Int) -> Int with Db, Net, Clock {
                let row = Db.load(k);
                let ts = Clock.now(0);
                Net.send(row +? ts)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s4", "s4.gift", src)
            .map_err(|d| format!("Scenario 4 failed: {}", render_diags(&d)))?;
        if rep.emitted_effect_traits
            != vec![
                "ClockEffect".to_owned(),
                "DbEffect".to_owned(),
                "NetEffect".to_owned(),
            ]
            || rep.static_evidence_signatures_verified != 1
            || !rep.zero_dyn_dispatch_verified
            || !rep.call_graph_sound
        {
            return Err(format!("Scenario 4 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 5 (Positive): Transitive 3-hop propagation (`A -> B -> C`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s5_transitive;

            effect Db {
                fn query(id: Int) -> Int;
            }

            effect Audit {
                fn log(v: Int) -> Int;
            }

            fn layer_c(id: Int) -> Int with Db {
                Db.query(id)
            }

            fn layer_b(id: Int) -> Int with Db {
                let v = layer_c(id);
                v +? 1
            }

            fn layer_a(id: Int) -> Int with Db, Audit {
                let v = layer_b(id);
                Audit.log(v)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s5", "s5.gift", src)
            .map_err(|d| format!("Scenario 5 failed: {}", render_diags(&d)))?;
        if rep.static_evidence_signatures_verified != 3
            || rep.emitted_effect_traits != vec!["AuditEffect".to_owned(), "DbEffect".to_owned()]
            || !rep.call_graph_sound
            || !rep.zero_dyn_dispatch_verified
        {
            return Err(format!("Scenario 5 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 6 (Positive): Pure helper called from effectful caller
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s6_pure_helper;

            effect Db {
                fn store(v: Int) -> Int;
            }

            effect Audit {
                fn emit(v: Int) -> Int;
            }

            fn compute_fee(amount: Int) -> Int {
                amount +? 5
            }

            fn charge_with_fee(amount: Int) -> Int with Db, Audit {
                let total = compute_fee(amount);
                let saved = Db.store(total);
                Audit.emit(saved)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s6", "s6.gift", src)
            .map_err(|d| format!("Scenario 6 failed: {}", render_diags(&d)))?;
        if rep.pure_functions != vec!["compute_fee".to_owned()]
            || rep.static_evidence_signatures_verified != 1
            || !rep.call_graph_sound
            || !rep.zero_dyn_dispatch_verified
        {
            return Err(format!("Scenario 6 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 7 (Positive): Mixed module Stage 6B VM capability gating
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s7_vm_gate;

            effect Db {
                fn ping(v: Int) -> Int;
            }

            fn pure_entry() -> Int {
                let a = 10;
                let b = 32;
                a +? b
            }

            fn effectful_entry() -> Int with Db {
                Db.ping(1)
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s7", "s7.gift", src)
            .map_err(|d| format!("Scenario 7 failed: {}", render_diags(&d)))?;
        if rep.pure_functions != vec!["pure_entry".to_owned()]
            || rep.static_evidence_signatures_verified != 1
            || !rep.call_graph_sound
        {
            return Err(format!("Scenario 7 unexpected report: {rep:?}"));
        }
        let vm_ok = spine_run_source("s7.gift", src, "pure_entry")
            .map_err(|d| format!("Scenario 7 pure VM failed: {}", render_diags(&d)))?;
        if vm_ok.value != gift_v1_frontend::vm_full_compiler::VmVal::Int(42)
            || vm_ok.fuel_used > vm_ok.wcf_upper
        {
            return Err(format!("Scenario 7 pure VM mismatch: {vm_ok:?}"));
        }
        let vm_err = spine_run_source("s7.gift", src, "effectful_entry")
            .err()
            .ok_or_else(|| "Scenario 7 expected VM to gate effectful_entry".to_owned())?;
        if !vm_err
            .iter()
            .any(|d| d.message.contains(ERR_E_VM_EFFECTFUL_ENTRY))
        {
            return Err(format!(
                "Scenario 7 expected {}, got: {}",
                ERR_E_VM_EFFECTFUL_ENTRY,
                render_diags(&vm_err)
            ));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 8 (Positive): Plus-delimited row (`with Db + Clock`) + branches
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s8_plus_branch;

            effect Db {
                fn read(k: Int) -> Int;
            }

            effect Clock {
                fn tick(n: Int) -> Int;
            }

            fn conditional_io(flag: Bool, k: Int) -> Int with Db + Clock {
                if flag {
                    Db.read(k)
                } else {
                    Clock.tick(k)
                }
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s8", "s8.gift", src)
            .map_err(|d| format!("Scenario 8 failed: {}", render_diags(&d)))?;
        if rep.emitted_effect_traits != vec!["ClockEffect".to_owned(), "DbEffect".to_owned()]
            || rep.static_evidence_signatures_verified != 1
            || !rep.call_graph_sound
            || !rep.zero_dyn_dispatch_verified
        {
            return Err(format!("Scenario 8 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 9 (Positive): Diamond call graph merging disjoint effect rows
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s9_diamond;

            effect Db {
                fn fetch(id: Int) -> Int;
            }

            effect Audit {
                fn trace(v: Int) -> Int;
            }

            effect Clock {
                fn stamp(v: Int) -> Int;
            }

            fn pure_norm(x: Int) -> Int {
                x +? 100
            }

            fn left_branch(id: Int) -> Int with Db, Clock {
                let v = Db.fetch(id);
                let t = Clock.stamp(v);
                pure_norm(t)
            }

            fn right_branch(id: Int) -> Int with Audit, Clock {
                let v = Audit.trace(id);
                let t = Clock.stamp(v);
                pure_norm(t)
            }

            fn diamond_top(id: Int) -> Int with Db, Audit, Clock {
                let l = left_branch(id);
                let r = right_branch(id);
                l +? r
            }
        "#;
        let rep = verify_effect_evidence_pipeline("eff_s9", "s9.gift", src)
            .map_err(|d| format!("Scenario 9 failed: {}", render_diags(&d)))?;
        if rep.pure_functions != vec!["pure_norm".to_owned()]
            || rep.static_evidence_signatures_verified != 3
            || rep.emitted_effect_traits
                != vec![
                    "AuditEffect".to_owned(),
                    "ClockEffect".to_owned(),
                    "DbEffect".to_owned(),
                ]
            || !rep.call_graph_sound
            || !rep.zero_dyn_dispatch_verified
        {
            return Err(format!("Scenario 9 unexpected report: {rep:?}"));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 10 (Negative): Pure function directly performing `Db.query`
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s10_neg_direct_pure;

            effect Db {
                fn query(id: Int) -> Int;
            }

            fn pure_direct(id: Int) -> Int {
                Db.query(id)
            }
        "#;
        let diags = verify_effect_evidence_pipeline("eff_s10", "s10.gift", src)
            .err()
            .ok_or_else(|| format!("Scenario 10 expected {}", ERR_E_EFF_PURE_VIOLATION))?;
        if !has_eff_diag(&diags, ERR_E_EFF_PURE_VIOLATION) {
            return Err(format!(
                "Scenario 10 missing {}: {}",
                ERR_E_EFF_PURE_VIOLATION,
                render_diags(&diags)
            ));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 11 (Negative): Pure caller invoking effectful callee
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s11_neg_pure_calls_eff;

            effect Db {
                fn query(id: Int) -> Int;
            }

            fn leaf_db(id: Int) -> Int with Db {
                Db.query(id)
            }

            fn pure_caller(id: Int) -> Int {
                leaf_db(id)
            }
        "#;
        let diags = verify_effect_evidence_pipeline("eff_s11", "s11.gift", src)
            .err()
            .ok_or_else(|| format!("Scenario 11 expected {}", ERR_E_EFF_PURE_VIOLATION))?;
        if !has_eff_diag(&diags, ERR_E_EFF_PURE_VIOLATION)
            || !diags
                .iter()
                .any(|d| d.derivation.iter().any(|s| s.contains("leaf_db")))
        {
            return Err(format!(
                "Scenario 11 missing {} witness chain: {}",
                ERR_E_EFF_PURE_VIOLATION,
                render_diags(&diags)
            ));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 12 (Negative): Transitive 3-hop pure violation (`A -> B -> C`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s12_neg_transitive_pure;

            effect Db {
                fn query(id: Int) -> Int;
            }

            fn leaf_db(id: Int) -> Int with Db {
                Db.query(id)
            }

            fn mid_service(id: Int) -> Int with Db {
                leaf_db(id)
            }

            fn pure_entry(id: Int) -> Int {
                mid_service(id)
            }
        "#;
        let diags = verify_effect_evidence_pipeline("eff_s12", "s12.gift", src)
            .err()
            .ok_or_else(|| format!("Scenario 12 expected {}", ERR_E_EFF_PURE_VIOLATION))?;
        let has_chain = diags.iter().any(|d| {
            d.code == ERR_E_EFF_PURE_VIOLATION
                && d.derivation
                    .iter()
                    .any(|s| s.contains("mid_service") && s.contains("leaf_db"))
        });
        if !has_chain {
            return Err(format!(
                "Scenario 12 missing 3-hop witness chain: {}",
                render_diags(&diags)
            ));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 13 (Negative): Missing sub-effect in caller signature (`Db` vs `Db, Audit`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s13_neg_missing_subeffect;

            effect Db {
                fn query(id: Int) -> Int;
            }

            effect Audit {
                fn record(v: Int) -> Int;
            }

            fn charge(id: Int) -> Int with Db, Audit {
                let v = Db.query(id);
                Audit.record(v)
            }

            fn partial_caller(id: Int) -> Int with Db {
                charge(id)
            }
        "#;
        let diags = verify_effect_evidence_pipeline("eff_s13", "s13.gift", src)
            .err()
            .ok_or_else(|| "Scenario 13 expected E-EFF-* rejection".to_owned())?;
        if !diags
            .iter()
            .any(|d| d.code.starts_with("E-EFF-") && d.message.contains("Audit"))
        {
            return Err(format!(
                "Scenario 13 expected E-EFF-* mentioning Audit, got: {}",
                render_diags(&diags)
            ));
        }
        verified += 1;
    }

    // ------------------------------------------------------------------------
    // Scenario 14 (Negative): Missing transitive third effect (`Db, Net` vs `Db, Net, Clock`)
    // ------------------------------------------------------------------------
    {
        let src = r#"
            module eff.s14_neg_missing_third;

            effect Db {
                fn load(k: Int) -> Int;
            }

            effect Net {
                fn push(v: Int) -> Int;
            }

            effect Clock {
                fn now(tz: Int) -> Int;
            }

            fn leaf_clock() -> Int with Clock {
                Clock.now(0)
            }

            fn mid_sync(k: Int) -> Int with Db, Net, Clock {
                let v = Db.load(k);
                let ts = leaf_clock();
                Net.push(v +? ts)
            }

            fn outer_missing_clock(k: Int) -> Int with Db, Net {
                mid_sync(k)
            }
        "#;
        let diags = verify_effect_evidence_pipeline("eff_s14", "s14.gift", src)
            .err()
            .ok_or_else(|| "Scenario 14 expected E-EFF-* rejection".to_owned())?;
        if !diags
            .iter()
            .any(|d| d.code.starts_with("E-EFF-") && d.message.contains("Clock"))
        {
            return Err(format!(
                "Scenario 14 expected E-EFF-* mentioning Clock, got: {}",
                render_diags(&diags)
            ));
        }
        verified += 1;
    }

    Ok(verified)
}

// ============================================================================
// Independent Call-Graph Effect Containment Verifier
// ============================================================================

#[derive(Debug, Clone, Default)]
struct DirectFnEffects {
    callees: BTreeSet<String>,
    performed: BTreeSet<String>,
}

fn verify_call_graph_effect_inclusion(
    program: &Program,
    file_name: &str,
    diags: &mut Vec<UnifiedDiagnostic>,
) -> bool {
    let mut fn_map: BTreeMap<String, &FnDecl> = BTreeMap::new();
    let mut direct_map: BTreeMap<String, DirectFnEffects> = BTreeMap::new();

    for func in &program.functions {
        fn_map.insert(func.name.clone(), func);
        let mut direct = DirectFnEffects::default();
        collect_direct_effects_in_block(&func.body, &mut direct);
        direct_map.insert(func.name.clone(), direct);
    }

    // Fixed-point closure of transitive required effects for every function.
    let mut transitive_required: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, direct) in &direct_map {
        let mut req = direct.performed.clone();
        for callee in &direct.callees {
            if let Some(callee_decl) = fn_map.get(callee) {
                for eff in &callee_decl.effects {
                    req.insert(eff.clone());
                }
            }
        }
        transitive_required.insert(name.clone(), req);
    }

    let mut changed = true;
    while changed {
        changed = false;
        for (name, direct) in &direct_map {
            let mut merged = transitive_required.get(name).cloned().unwrap_or_default();
            for callee in &direct.callees {
                if let Some(callee_req) = transitive_required.get(callee) {
                    for eff in callee_req {
                        if merged.insert(eff.clone()) {
                            changed = true;
                        }
                    }
                }
            }
            transitive_required.insert(name.clone(), merged);
        }
    }

    let mut all_sound = true;
    for func in &program.functions {
        let declared_row = if func.effects.is_empty() {
            EffectRow::pure()
        } else {
            EffectRow::closed(func.effects.iter().cloned())
        };
        let req_set = transitive_required
            .get(&func.name)
            .cloned()
            .unwrap_or_default();
        if req_set.is_empty() {
            continue;
        }
        let req_open = EffectRow::open(req_set.iter().cloned(), "_audit_slack");
        if let Err(err) = unify_effect_rows(&declared_row, &req_open) {
            all_sound = false;
            diags.push(UnifiedDiagnostic {
                code: if declared_row.is_pure() {
                    ERR_E_EFF_PURE_VIOLATION.to_owned()
                } else {
                    ERR_E_EFF_UNHANDLED.to_owned()
                },
                stage: STAGE_3.to_owned(),
                file: file_name.to_owned(),
                line: func.span.line.max(1),
                col: func.span.col.max(1),
                message: format!(
                    "independent call-graph effect audit failed for `{}`: {err}",
                    func.name
                ),
                derivation: vec![
                    format!("declared effect row for `{}`: {declared_row}", func.name),
                    format!(
                        "transitive required effects: {}",
                        EffectRow::closed(req_set.iter().cloned())
                    ),
                ],
                witness: Some(err.to_string()),
                fix_hint: format!(
                    "Declare all transitively required effects in `fn {}`'s `with` clause.",
                    func.name
                ),
            });
        }
    }

    all_sound
}

fn collect_direct_effects_in_block(block: &Block, out: &mut DirectFnEffects) {
    for stmt in &block.stmts {
        collect_direct_effects_in_stmt(stmt, out);
    }
    if let Some(tail) = &block.tail {
        collect_direct_effects_in_expr(tail, out);
    }
}

fn collect_direct_effects_in_stmt(stmt: &Stmt, out: &mut DirectFnEffects) {
    match stmt {
        Stmt::Let { value, .. }
        | Stmt::Var { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::Return { value, .. } => {
            collect_direct_effects_in_expr(value, out);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_direct_effects_in_expr(start, out);
            collect_direct_effects_in_expr(end, out);
            collect_direct_effects_in_block(body, out);
        }
        Stmt::Expr { expr, .. } => {
            collect_direct_effects_in_expr(expr, out);
        }
    }
}

fn collect_direct_effects_in_expr(expr: &Expr, out: &mut DirectFnEffects) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_direct_effects_in_expr(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_direct_effects_in_expr(lhs, out);
            collect_direct_effects_in_expr(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_direct_effects_in_expr(cond, out);
            collect_direct_effects_in_expr(then_expr, out);
            collect_direct_effects_in_expr(else_expr, out);
        }
        Expr::Call { name, args } => {
            out.callees.insert(name.clone());
            for arg in args {
                collect_direct_effects_in_expr(arg, out);
            }
        }
        Expr::Perform {
            effect_name, args, ..
        } => {
            out.performed.insert(effect_name.clone());
            for arg in args {
                collect_direct_effects_in_expr(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_direct_effects_in_expr(fexpr, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_direct_effects_in_expr(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_direct_effects_in_expr(scrutinee, out);
            for arm in arms {
                collect_direct_effects_in_expr(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_direct_effects_in_block(block, out),
    }
}

// ============================================================================
// Stage 6A Rust 2024 Codegen Inspection Helpers
// ============================================================================

/// Mirrors `rust0_master_backend::effect_trait_name` deterministically.
fn expected_effect_trait_name(effect: &str) -> String {
    let mut pascal = String::with_capacity(effect.len());
    let mut cap_next = true;
    for ch in effect.trim().chars() {
        if ch == '_' || ch == '-' {
            cap_next = true;
        } else if cap_next {
            pascal.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            pascal.push(ch);
        }
    }
    if pascal.ends_with("Effect") {
        pascal
    } else {
        format!("{pascal}Effect")
    }
}

/// Extracts all emitted `pub trait <Name>` declarations from `lib_rs` in sorted order.
fn extract_emitted_effect_traits(lib_rs: &str) -> Vec<String> {
    let mut traits: BTreeSet<String> = BTreeSet::new();
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub trait ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                traits.insert(name);
            }
        }
    }
    traits.into_iter().collect()
}

/// Locates the full `pub fn <fn_name>...` signature header (up to `{`) in `lib_rs`.
fn find_emitted_fn_signature(lib_rs: &str, fn_name: &str) -> Option<String> {
    let prefix_paren = format!("pub fn {fn_name}(");
    let prefix_generic = format!("pub fn {fn_name}<");
    let lines: Vec<&str> = lib_rs.lines().collect();

    for (idx, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.starts_with(&prefix_paren) || trimmed.starts_with(&prefix_generic) {
            let mut header = trimmed.to_owned();
            let mut next_idx = idx + 1;
            while !header.contains('{') && next_idx < lines.len() {
                header.push(' ');
                header.push_str(lines[next_idx].trim());
                next_idx += 1;
            }
            return Some(header);
        }
    }
    None
}

/// Returns `true` if the emitted function signature carries a static mutable evidence
/// parameter (`eff: &mut E` or `eff: &mut __Eff`).
fn has_evidence_param(sig: &str) -> bool {
    sig.contains("eff: &mut E") || sig.contains("eff: &mut __Eff")
}

/// Returns `true` if `sig` declares static generic bounds covering every expected trait.
fn has_static_evidence_bounds(sig: &str, expected_traits: &[String]) -> bool {
    let has_generic_decl = sig.contains("<E:")
        || sig.contains("<__Eff:")
        || sig.contains("where __Eff:")
        || sig.contains("where E:");
    if !has_generic_decl {
        return false;
    }
    expected_traits
        .iter()
        .all(|trait_name| contains_ident_token(sig, trait_name))
}

/// Verifies that no non-comment line of `lib_rs` uses `dyn` dynamic dispatch.
fn verify_zero_dyn_dispatch(lib_rs: &str) -> bool {
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("///")
            || trimmed.starts_with("//!")
        {
            continue;
        }
        let code_only = strip_inline_block_comments(trimmed);
        if line_contains_dyn_dispatch(&code_only) {
            return false;
        }
    }
    true
}

fn line_contains_dyn_dispatch(code: &str) -> bool {
    code.contains("dyn ")
        || code.contains("dyn\t")
        || code.contains("Box<dyn")
        || code.contains("&dyn ")
        || code.contains("&mut dyn ")
}

fn strip_inline_block_comments(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        if let Some(end) = after_start.find("*/") {
            rest = &after_start[end + 2..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn contains_ident_token(source: &str, ident: &str) -> bool {
    let bytes = source.as_bytes();
    let needle = ident.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return false;
    }
    let mut i: usize = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let prev_is_ident = i > 0 && is_ident_continue(bytes[i - 1]);
            let after = i + needle.len();
            let next_is_ident = after < bytes.len() && is_ident_continue(bytes[after]);
            if !prev_is_ident && !next_is_ident {
                return true;
            }
        }
        i += 1;
    }
    false
}

const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn has_eff_diag(diags: &[UnifiedDiagnostic], code: &str) -> bool {
    diags.iter().any(|d| d.code == code)
}

fn render_diags(diags: &[UnifiedDiagnostic]) -> String {
    diags
        .iter()
        .map(UnifiedDiagnostic::render_human)
        .collect::<Vec<String>>()
        .join("\n")
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` Static Evidence-Passing
// Differential Batch Verifier for Effectful `.gift` Programs
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EffectSpec {
    name: &'static str,
    op: &'static str,
    param: &'static str,
    evidence_tag: u64,
}

const EFFECT_CATALOG: [EffectSpec; 5] = [
    EffectSpec {
        name: "Db",
        op: "query",
        param: "id",
        evidence_tag: 11,
    },
    EffectSpec {
        name: "Audit",
        op: "record",
        param: "val",
        evidence_tag: 17,
    },
    EffectSpec {
        name: "Net",
        op: "send",
        param: "pkt",
        evidence_tag: 23,
    },
    EffectSpec {
        name: "Clock",
        op: "now",
        param: "tz",
        evidence_tag: 29,
    },
    EffectSpec {
        name: "Cache",
        op: "fetch",
        param: "key",
        evidence_tag: 31,
    },
];

const EFF_LOWER_STEMS: [&str; 10] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
];

const EFF_UPPER_STEMS: [&str; 10] = [
    "Ledger", "Vault", "Escrow", "Order", "Clearing", "Custody", "Coupon", "Batch", "Pocket",
    "Journal",
];

const EFF_VARIANT_STEMS: [&str; 6] = ["Credit", "Debit", "Fee", "Rebate", "Settle", "Sweep"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct GeneratedEffectfulCase {
    seed: u64,
    effects: Vec<EffectSpec>,
    source: String,
    expected_oracle: i128,
}

fn fresh_eff_lower(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&EFF_LOWER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}_{stem}_{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn fresh_eff_upper(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&EFF_UPPER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}{stem}{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn eval_eff_cmp(cmp_idx: usize, lhs: i128, rhs: i128) -> (&'static str, bool) {
    match cmp_idx % 6 {
        0 => ("==", lhs == rhs),
        1 => ("!=", lhs != rhs),
        2 => ("<", lhs < rhs),
        3 => ("<=", lhs <= rhs),
        4 => (">", lhs > rhs),
        _ => (">=", lhs >= rhs),
    }
}

/// Deterministic static capability witness tag for an emitted `<Eff>Effect` trait name.
fn evidence_tag_for_trait(trait_name: &str) -> u64 {
    for spec in EFFECT_CATALOG {
        if expected_effect_trait_name(spec.name) == trait_name {
            return spec.evidence_tag;
        }
    }
    // Deterministic non-zero FNV-1a fallback for any custom effect trait name.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in trait_name.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash % 97) + 3
}

/// Synthesizes a zero-`dyn`, zero-allocation concrete `pub struct StaticEvidence;`
/// implementing every emitted static effect trait inside a bundled `case_k` module.
fn synthesize_static_evidence_impls(emitted_traits: &[String]) -> String {
    let mut out = String::with_capacity(emitted_traits.len() * 128 + 64);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Zero-allocation, zero-`dyn` concrete static evidence witness."
    );
    let _ = writeln!(out, "pub struct StaticEvidence;");
    for trait_name in emitted_traits {
        let tag = evidence_tag_for_trait(trait_name);
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {trait_name} for StaticEvidence {{");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    fn evidence_tag(&self) -> u64 {{");
        let _ = writeln!(out, "        {tag}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }
    out
}

/// Strips crate-level `#![forbid(unsafe_code)]` and inner `//!` doc comments so
/// Stage 6A emitted `lib.rs` can be embedded directly inside `pub mod case_k { ... }`.
fn strip_crate_header_for_effectful_module(lib_rs: &str) -> String {
    let mut body = String::with_capacity(lib_rs.len());
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if trimmed == "#![forbid(unsafe_code)]" || trimmed.starts_with("//!") {
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    body
}

/// Deterministically generates a rich effectful `.gift` program combining:
///
///   1 to 3 declared effects (`with Db`, `with Db, Audit`, `with Db, Net, Clock`, etc.)
///
///   Nominal 3-variant `Enum` and 3-field `Record`
///
///   Pure helpers (classifier, exhaustive `match` scorer, record evaluator)
///
///   Pure 0-arg `pure_oracle() -> Int` anchor executable on `gift-vm`
///
///   Multi-hop effectful helpers calling pure helpers and effectful callees
///
///   Bounded `for` loop with mutable `var` accumulator
///
///   Effectful entry `fn main() -> Int with ...`
fn generate_effectful_diff_case(
    idx: usize,
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedEffectfulCase {
    let effect_count = 1 + (idx % 3); // Cycles deterministically across 1, 2, and 3 effects.
    let start_eff = rng.next_usize(EFFECT_CATALOG.len());
    let stride = 1 + rng.next_usize(EFFECT_CATALOG.len() - 1);
    let mut selected_effects: Vec<EffectSpec> = Vec::with_capacity(effect_count);
    let mut chosen_indices: BTreeSet<usize> = BTreeSet::new();
    let mut cursor = start_eff;
    while selected_effects.len() < effect_count {
        if chosen_indices.insert(cursor) {
            selected_effects.push(EFFECT_CATALOG[cursor]);
        }
        cursor = (cursor + stride) % EFFECT_CATALOG.len();
    }

    let row_sep = if rng.next_usize(2) == 0 { ", " } else { " + " };

    let mut used = BTreeSet::new();
    let mod_leaf = fresh_eff_lower(rng, &mut used, "effmod");
    let rec_name = fresh_eff_upper(rng, &mut used, "Rec");
    let enum_name = fresh_eff_upper(rng, &mut used, "Kind");
    let f1 = fresh_eff_lower(rng, &mut used, "gross");
    let f2 = fresh_eff_lower(rng, &mut used, "basis");
    let f3 = fresh_eff_lower(rng, &mut used, "tier");

    let classify_fn = fresh_eff_lower(rng, &mut used, "classify");
    let score_fn = fresh_eff_lower(rng, &mut used, "score");
    let eval_fn = fresh_eff_lower(rng, &mut used, "eval_pure");
    let leaf_eff_fn = fresh_eff_lower(rng, &mut used, "leaf_eff");
    let mid_eff_fn = fresh_eff_lower(rng, &mut used, "mid_eff");
    let top_eff_fn = fresh_eff_lower(rng, &mut used, "top_eff");
    let loop_eff_fn = fresh_eff_lower(rng, &mut used, "accum_eff");

    let idx_p = fresh_eff_lower(rng, &mut used, "idx");
    let k_p = fresh_eff_lower(rng, &mut used, "k");
    let base_p = fresh_eff_lower(rng, &mut used, "b");
    let rec_p = fresh_eff_lower(rng, &mut used, "entry");
    let adj_v = fresh_eff_lower(rng, &mut used, "adj");
    let scored_v = fresh_eff_lower(rng, &mut used, "scored");

    let leaf_rec_p = fresh_eff_lower(rng, &mut used, "lrec");
    let leaf_pure_v = fresh_eff_lower(rng, &mut used, "lpure");
    let leaf_tag_v = fresh_eff_lower(rng, &mut used, "ltag");

    let mid_rec_p = fresh_eff_lower(rng, &mut used, "mrec");
    let mid_sub_v = fresh_eff_lower(rng, &mut used, "msub");
    let mid_tag_v = fresh_eff_lower(rng, &mut used, "mtag");

    let top_rec_p = fresh_eff_lower(rng, &mut used, "trec");
    let top_sub_v = fresh_eff_lower(rng, &mut used, "tsub");
    let top_tag_v = fresh_eff_lower(rng, &mut used, "ttag");

    let seed_p = fresh_eff_lower(rng, &mut used, "seed_in");
    let step_p = fresh_eff_lower(rng, &mut used, "step_in");
    let rounds_p = fresh_eff_lower(rng, &mut used, "rounds_in");
    let total_v = fresh_eff_lower(rng, &mut used, "total");
    let loop_i = fresh_eff_lower(rng, &mut used, "i");
    let delta_v = fresh_eff_lower(rng, &mut used, "delta");
    let g_v = fresh_eff_lower(rng, &mut used, "g");
    let h_delta_v = fresh_eff_lower(rng, &mut used, "hd");
    let h_v = fresh_eff_lower(rng, &mut used, "h");
    let entry_v = fresh_eff_lower(rng, &mut used, "item");
    let step_v = fresh_eff_lower(rng, &mut used, "step_val");

    let o_total = fresh_eff_lower(rng, &mut used, "ototal");
    let o_i = fresh_eff_lower(rng, &mut used, "oi");
    let o_delta = fresh_eff_lower(rng, &mut used, "odelta");
    let o_g = fresh_eff_lower(rng, &mut used, "og");
    let o_hdelta = fresh_eff_lower(rng, &mut used, "ohd");
    let o_h = fresh_eff_lower(rng, &mut used, "oh");
    let o_item = fresh_eff_lower(rng, &mut used, "oitem");
    let o_step = fresh_eff_lower(rng, &mut used, "ostep");
    let o_closing = fresh_eff_lower(rng, &mut used, "oclose");
    let o_tail = fresh_eff_lower(rng, &mut used, "otail");

    let batch_v = fresh_eff_lower(rng, &mut used, "batch");
    let closing_v = fresh_eff_lower(rng, &mut used, "closing");
    let tail_v = fresh_eff_lower(rng, &mut used, "tail");

    let v_offset = rng.next_usize(EFF_VARIANT_STEMS.len());
    let variants: [String; 3] = [
        format!("{}0", EFF_VARIANT_STEMS[v_offset % EFF_VARIANT_STEMS.len()]),
        format!(
            "{}1",
            EFF_VARIANT_STEMS[(v_offset + 1) % EFF_VARIANT_STEMS.len()]
        ),
        format!(
            "{}2",
            EFF_VARIANT_STEMS[(v_offset + 2) % EFF_VARIANT_STEMS.len()]
        ),
    ];

    let w0 = rng.range_i128(2, 9);
    let w1 = rng.range_i128(2, 7);
    let w2 = rng.range_i128(1, 9);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_eff_cmp(cmp_idx, 0, 0);
    let bonus = rng.range_i128(1, 20);

    let init_acc = rng.range_i128(0, 35);
    let base_gross = rng.range_i128(10, 60);
    let step_inc = rng.range_i128(2, 15);
    let h_scale = rng.range_i128(1, 8);
    let rounds = rng.range_i128(3, 6);

    let close_f1 = rng.range_i128(15, 75);
    let close_f2 = rng.range_i128(5, 55);
    let close_variant_idx = rng.next_usize(3);
    let tail_is_add = rng.next_usize(2) == 0;
    let tail_op = if tail_is_add { "+?" } else { "-?" };

    let eff_tag_sum: i128 = selected_effects
        .iter()
        .map(|e| i128::from(e.evidence_tag))
        .sum();

    let eval_record = |v1: i128, v2: i128, v_idx: usize| -> i128 {
        let (_, cond) = eval_eff_cmp(cmp_idx, v1, v2);
        let adj = if cond { v1 + v2 } else { v1 - v2 };
        let scored = match v_idx {
            0 => adj + w0,
            1 => adj * w1,
            _ => adj - w2,
        };
        scored + bonus
    };

    let mut oracle_total = init_acc;
    for i in 0..rounds {
        let g = base_gross + i * step_inc;
        let h = step_inc + i * h_scale;
        let v_idx = if i == 0 {
            0
        } else if i == 1 {
            1
        } else {
            2
        };
        oracle_total += eval_record(g, h, v_idx) + eff_tag_sum;
    }
    let closing_score = eval_record(close_f1, close_f2, close_variant_idx) + eff_tag_sum;
    let expected_oracle = if tail_is_add {
        oracle_total + closing_score
    } else {
        oracle_total - closing_score
    };

    let mut effect_decls = String::new();
    for eff in &selected_effects {
        let _ = writeln!(
            effect_decls,
            "effect {} {{\n    fn {}({}: Int) -> Int;\n}}\n",
            eff.name, eff.op, eff.param
        );
    }

    let e0 = selected_effects[0];
    let row_1 = e0.name.to_owned();

    let mut eff_helpers = String::new();
    let _ = writeln!(
        eff_helpers,
        "fn {leaf_eff_fn}({leaf_rec_p}: {rec_name}) -> Int with {row_1} {{\n\
         \x20   let {leaf_pure_v} = {eval_fn}({leaf_rec_p});\n\
         \x20   let {leaf_tag_v} = {e0_name}.{e0_op}({leaf_pure_v});\n\
         \x20   {leaf_pure_v} +? {leaf_tag_v}\n\
         }}\n",
        e0_name = e0.name,
        e0_op = e0.op
    );

    let (full_row, entry_eff_fn) = if effect_count == 1 {
        (row_1, leaf_eff_fn.as_str())
    } else if effect_count == 2 {
        let e1 = selected_effects[1];
        let row_2 = format!("{}{row_sep}{}", e0.name, e1.name);
        let _ = writeln!(
            eff_helpers,
            "fn {mid_eff_fn}({mid_rec_p}: {rec_name}) -> Int with {row_2} {{\n\
             \x20   let {mid_sub_v} = {leaf_eff_fn}({mid_rec_p});\n\
             \x20   let {mid_tag_v} = {e1_name}.{e1_op}({mid_sub_v});\n\
             \x20   {mid_sub_v} +? {mid_tag_v}\n\
             }}\n",
            e1_name = e1.name,
            e1_op = e1.op
        );
        (row_2, mid_eff_fn.as_str())
    } else {
        let e1 = selected_effects[1];
        let e2 = selected_effects[2];
        let row_2 = format!("{}{row_sep}{}", e0.name, e1.name);
        let row_3 = format!("{}{row_sep}{}{row_sep}{}", e0.name, e1.name, e2.name);
        let _ = writeln!(
            eff_helpers,
            "fn {mid_eff_fn}({mid_rec_p}: {rec_name}) -> Int with {row_2} {{\n\
             \x20   let {mid_sub_v} = {leaf_eff_fn}({mid_rec_p});\n\
             \x20   let {mid_tag_v} = {e1_name}.{e1_op}({mid_sub_v});\n\
             \x20   {mid_sub_v} +? {mid_tag_v}\n\
             }}\n",
            e1_name = e1.name,
            e1_op = e1.op
        );
        let _ = writeln!(
            eff_helpers,
            "fn {top_eff_fn}({top_rec_p}: {rec_name}) -> Int with {row_3} {{\n\
             \x20   let {top_sub_v} = {mid_eff_fn}({top_rec_p});\n\
             \x20   let {top_tag_v} = {e2_name}.{e2_op}({top_sub_v});\n\
             \x20   {top_sub_v} +? {top_tag_v}\n\
             }}\n",
            e2_name = e2.name,
            e2_op = e2.op
        );
        (row_3, top_eff_fn.as_str())
    };

    let close_variant = &variants[close_variant_idx];
    let source = format!(
        "module eff.live_{mod_leaf};\n\n\
         {effect_decls}\
         type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {classify_fn}({idx_p}: Int) -> {enum_name} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         \x20       {enum_name}.{v0} => {base_p} +? {w0},\n\
         \x20       {enum_name}.{v1} => {base_p} *? {w1},\n\
         \x20       {enum_name}.{v2} => {base_p} -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn {eval_fn}({rec_p}: {rec_name}) -> Int {{\n\
         \x20   let {adj_v} = if {rec_p}.{f1} {cmp_op} {rec_p}.{f2} {{\n\
         \x20       {rec_p}.{f1} +? {rec_p}.{f2}\n\
         \x20   }} else {{\n\
         \x20       {rec_p}.{f1} -? {rec_p}.{f2}\n\
         \x20   }};\n\
         \x20   let {scored_v} = {score_fn}({rec_p}.{f3}, {adj_v});\n\
         \x20   {scored_v} +? {bonus}\n\
         }}\n\n\
         fn pure_oracle() -> Int {{\n\
         \x20   var {o_total}: Int = {init_acc};\n\
         \x20   for {o_i} in 0..{rounds} {{\n\
         \x20       let {o_delta} = {o_i} *? {step_inc};\n\
         \x20       let {o_g} = {base_gross} +? {o_delta};\n\
         \x20       let {o_hdelta} = {o_i} *? {h_scale};\n\
         \x20       let {o_h} = {step_inc} +? {o_hdelta};\n\
         \x20       let {o_item} = {rec_name} {{ {f1}: {o_g}, {f2}: {o_h}, {f3}: {classify_fn}({o_i}) }};\n\
         \x20       let {o_step} = {eval_fn}({o_item}) +? {eff_tag_sum};\n\
         \x20       {o_total} = {o_total} +? {o_step};\n\
         \x20   }}\n\
         \x20   let {o_closing} = {rec_name} {{ {f1}: {close_f1}, {f2}: {close_f2}, {f3}: {enum_name}.{close_variant} }};\n\
         \x20   let {o_tail} = {eval_fn}({o_closing}) +? {eff_tag_sum};\n\
         \x20   {o_total} {tail_op} {o_tail}\n\
         }}\n\n\
         {eff_helpers}\
         fn {loop_eff_fn}({seed_p}: Int, {step_p}: Int, {rounds_p}: Int) -> Int with {full_row} {{\n\
         \x20   var {total_v}: Int = {init_acc};\n\
         \x20   for {loop_i} in 0..{rounds_p} {{\n\
         \x20       let {delta_v} = {loop_i} *? {step_p};\n\
         \x20       let {g_v} = {seed_p} +? {delta_v};\n\
         \x20       let {h_delta_v} = {loop_i} *? {h_scale};\n\
         \x20       let {h_v} = {step_p} +? {h_delta_v};\n\
         \x20       let {entry_v} = {rec_name} {{ {f1}: {g_v}, {f2}: {h_v}, {f3}: {classify_fn}({loop_i}) }};\n\
         \x20       let {step_v} = {entry_eff_fn}({entry_v});\n\
         \x20       {total_v} = {total_v} +? {step_v};\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n\n\
         fn main() -> Int with {full_row} {{\n\
         \x20   let {batch_v} = {loop_eff_fn}({base_gross}, {step_inc}, {rounds});\n\
         \x20   let {closing_v} = {rec_name} {{ {f1}: {close_f1}, {f2}: {close_f2}, {f3}: {enum_name}.{close_variant} }};\n\
         \x20   let {tail_v} = {entry_eff_fn}({closing_v});\n\
         \x20   {batch_v} {tail_op} {tail_v}\n\
         }}\n",
        v0 = variants[0],
        v1 = variants[1],
        v2 = variants[2],
    );

    GeneratedEffectfulCase {
        seed,
        effects: selected_effects,
        source,
        expected_oracle,
    }
}

/// Deterministically generates `case_count` effectful `.gift` programs (each declaring
/// 1 to 3 effects, pure helpers, multi-hop effectful helpers, records/enums/loops, and
/// effectful `fn main() -> Int with ...`), verifies Stage 1–5 checking, call-graph effect
/// soundness, zero `dyn` dispatch, Stage 6B `gift-vm` parity (`pure_oracle`) + effectful
/// entry gating (`E-VM-EFFECTFUL-ENTRY`), emits Stage 6A Rust-0 into `pub mod case_k`,
/// synthesizes a zero-`dyn`, zero-allocation concrete `pub struct StaticEvidence;`
/// implementing every emitted effect trait inside `case_k`, compiles the entire batch with
/// a single live `rustc --edition 2024 -C opt-level=3 -D warnings` invocation, executes the
/// native binary calling `case_k::main(&mut case_k::StaticEvidence)`, and verifies 100%
/// bit-exact parity (`native_val == vm_val == oracle`) across every program.
pub fn run_effectful_live_rustc_differential_batch(
    base_seed: u64,
    case_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if case_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed);
    let mut bundled_rs = String::with_capacity(case_count * 3072 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    // (case_index, case_seed, vm_value, expected_oracle_value)
    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(case_count);

    for idx in 0..case_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = generate_effectful_diff_case(idx, case_seed, &mut case_rng);
        let file_name = format!("eff_live_diff_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("eff_live_diff_{idx}_{:016x}", case.seed);

        // 1. Run Stages 1-5 `spine_check_source` and full effect-evidence audit.
        if let Err(diags) = spine_check_source(&file_name, &case.source) {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): spine_check_source failed: {}",
                case.seed,
                render_diags(&diags)
            ));
            continue;
        }

        let audit = match verify_effect_evidence_pipeline(&crate_name, &file_name, &case.source) {
            Ok(a) => a,
            Err(diags) => {
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): verify_effect_evidence_pipeline failed: {}",
                    case.seed,
                    render_diags(&diags)
                ));
                continue;
            }
        };

        if !audit.call_graph_sound
            || !audit.zero_dyn_dispatch_verified
            || audit.emitted_effect_traits.len() != case.effects.len()
            || audit.static_evidence_signatures_verified < 3
        {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): unexpected effect audit report: {audit:?}",
                case.seed
            ));
            continue;
        }

        // 2. Run Stage 6B `gift-vm` on `pure_oracle` for exact `vm_val == oracle` parity
        //    and confirm effectful `main` is capability-gated with `E-VM-EFFECTFUL-ENTRY`.
        let vm_val = match spine_run_source(&file_name, &case.source, "pure_oracle") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => {
                        if n != case.expected_oracle {
                            report.parity_mismatches.push(format!(
                                "case #{idx} (seed=0x{:016x}): gift-vm={n}, oracle={}",
                                case.seed, case.expected_oracle
                            ));
                            continue;
                        }
                        n
                    }
                    other => {
                        report.parity_mismatches.push(format!(
                            "case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source(pure_oracle) failed: {}",
                    case.seed,
                    render_diags(&diags)
                ));
                continue;
            }
        };

        match spine_run_source(&file_name, &case.source, "main") {
            Ok(unexpected) => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): effectful main unexpectedly ran on pure VM: {unexpected:?}",
                    case.seed
                ));
                continue;
            }
            Err(diags) => {
                if !diags
                    .iter()
                    .any(|d| d.message.contains(ERR_E_VM_EFFECTFUL_ENTRY))
                {
                    report.parity_mismatches.push(format!(
                        "case #{idx} (seed=0x{:016x}): expected {} gating on effectful main, got: {}",
                        case.seed,
                        ERR_E_VM_EFFECTFUL_ENTRY,
                        render_diags(&diags)
                    ));
                    continue;
                }
            }
        }

        // 3. Emit Stage 6A Rust-0 via `spine_build_source` into `pub mod case_{idx}`
        //    with synthesized zero-`dyn`, zero-allocation `pub struct StaticEvidence;`.
        let built = match spine_build_source(&crate_name, &file_name, &case.source) {
            Ok(b) => b,
            Err(diags) => {
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    render_diags(&diags)
                ));
                continue;
            }
        };

        if !built
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): generated Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_effectful_module(&built.rust_artifact.lib_rs);
        let static_evidence_impls = synthesize_static_evidence_impls(&audit.emitted_effect_traits);
        if !verify_zero_dyn_dispatch(&static_evidence_impls) {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): synthesized StaticEvidence unexpectedly contains `dyn`",
                case.seed
            ));
            continue;
        }

        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        bundled_rs.push_str(&static_evidence_impls);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, case.expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    // 4. Emit outer `fn main()` calling `case_k::main(&mut case_k::StaticEvidence)`
    //    and verifying parity with `case_k::pure_oracle()` before printing `CASE:k:val`.
    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(bundled_rs, "    {{");
        let _ = writeln!(
            bundled_rs,
            "        let eff_val = case_{idx}::main(&mut case_{idx}::StaticEvidence);"
        );
        let _ = writeln!(
            bundled_rs,
            "        let pure_val = case_{idx}::pure_oracle();"
        );
        let _ = writeln!(
            bundled_rs,
            "        assert_eq!(eff_val, pure_val, \"case_{idx} native effectful vs pure_oracle mismatch\");"
        );
        let _ = writeln!(bundled_rs, "        println!(\"CASE:{idx}:{{eff_val}}\");");
        let _ = writeln!(bundled_rs, "    }}");
    }
    bundled_rs.push_str("}\n");

    let run_id = EFFECT_LIVE_DIFF_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_eff_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        case_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report.rustc_warnings_or_errors.push(format!(
            "failed to create temp dir {}: {err}",
            tmp_dir.display()
        ));
        return report;
    }

    let rs_path = tmp_dir.join("eff_batch_driver.rs");
    let bin_path = tmp_dir.join("eff_batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled Rust source: {err}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }

    let compile_out = match Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            report
                .rustc_warnings_or_errors
                .push(format!("failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
        .trim()
        .to_string();
    if !compile_out.status.success() {
        report
            .rustc_warnings_or_errors
            .push(if stderr_text.is_empty() {
                format!("rustc exited with status {}", compile_out.status)
            } else {
                stderr_text
            });
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }
    if !stderr_text.is_empty() {
        report.rustc_warnings_or_errors.push(stderr_text);
    }

    report.cases_compiled = expected_cases.len();

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            report
                .parity_mismatches
                .push(format!("failed to execute compiled batch binary: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled effectful batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("CASE:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next())
                && let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>())
            {
                native_results.insert(idx, val);
            }
        }
    }

    for &(idx, seed, vm_val, expected_oracle) in &expected_cases {
        match native_results.get(&idx).copied() {
            Some(native_val) if native_val == vm_val && native_val == expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
                ));
            }
        }
    }

    report
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_multi_effect_static_evidence_lowering_and_zero_dyn() {
        let src = r#"
            module audit.charge;

            effect Db {
                fn query(id: Int) -> Int;
            }

            effect Audit {
                fn record(amount: Int) -> Int;
            }

            fn pure_calc(x: Int) -> Int {
                x +? 10
            }

            fn charge(id: Int, delta: Int) -> Int with Db, Audit {
                let base = Db.query(id);
                let total = pure_calc(base +? delta);
                Audit.record(total)
            }
        "#;

        let report = verify_effect_evidence_pipeline("audit_charge", "charge.gift", src)
            .expect("valid multi-effect module must pass end-to-end audit");

        assert_eq!(report.pure_functions, vec!["pure_calc".to_owned()]);
        assert_eq!(
            report.effectful_functions.get("charge"),
            Some(&vec!["Audit".to_owned(), "Db".to_owned()])
        );
        assert_eq!(
            report.emitted_effect_traits,
            vec!["AuditEffect".to_owned(), "DbEffect".to_owned()]
        );
        assert_eq!(report.static_evidence_signatures_verified, 1);
        assert!(report.zero_dyn_dispatch_verified);
        assert!(report.call_graph_sound);
    }

    #[test]
    fn rejects_pure_caller_invoking_transitive_effectful_callee_with_witness_chain() {
        let src = r#"
            module audit.pure_violation;

            effect Db {
                fn query(id: Int) -> Int;
            }

            fn leaf_db(id: Int) -> Int with Db {
                Db.query(id)
            }

            fn mid_service(id: Int) -> Int with Db {
                leaf_db(id)
            }

            fn pure_calc(id: Int) -> Int {
                mid_service(id)
            }
        "#;

        let diags = verify_effect_evidence_pipeline("audit_pure_viol", "viol.gift", src)
            .expect_err("pure caller invoking effectful callee must be rejected");

        let viol = diags
            .iter()
            .find(|d| d.code == ERR_E_EFF_PURE_VIOLATION)
            .expect("expected pure-violation diagnostic");
        assert!(
            viol.derivation.iter().any(|step| {
                step.contains("pure_calc")
                    && step.contains("mid_service")
                    && step.contains("leaf_db")
                    && step.contains("Db.query")
            }),
            "expected full call-graph witness chain, got: {:?}",
            viol.derivation
        );
    }

    #[test]
    fn rejects_effectful_caller_missing_sub_effect() {
        let src = r#"
            module audit.subeffect;

            effect Db {
                fn read(id: Int) -> Int;
            }

            effect Audit {
                fn write(v: Int) -> Int;
            }

            fn charge(id: Int) -> Int with Db, Audit {
                let v = Db.read(id);
                Audit.write(v)
            }

            fn incomplete_caller(id: Int) -> Int with Db {
                charge(id)
            }
        "#;

        let diags = verify_effect_evidence_pipeline("audit_subeff", "subeff.gift", src)
            .expect_err("caller missing Audit sub-effect must be rejected");

        assert!(
            diags
                .iter()
                .any(|d| d.code.starts_with("E-EFF-") && d.message.contains("Audit")),
            "expected E-EFF-* mentioning Audit, got: {:?}",
            diags
        );
    }

    #[test]
    fn verifies_transitive_three_hop_chain_and_pure_vm_capability_gating() {
        let src = r#"
            module audit.chain_vm;

            effect Db {
                fn fetch(k: Int) -> Int;
            }

            effect Net {
                fn send(v: Int) -> Int;
            }

            fn pure_entry() -> Int {
                let x = 21;
                x +? x
            }

            fn hop_c(k: Int) -> Int with Db {
                Db.fetch(k)
            }

            fn hop_b(k: Int) -> Int with Db {
                hop_c(k) +? 1
            }

            fn hop_a(k: Int) -> Int with Db, Net {
                let v = hop_b(k);
                Net.send(v)
            }
        "#;

        let report = verify_effect_evidence_pipeline("audit_chain_vm", "chain.gift", src)
            .expect("transitive chain must verify cleanly");
        assert_eq!(report.pure_functions, vec!["pure_entry".to_owned()]);
        assert_eq!(report.static_evidence_signatures_verified, 3);
        assert_eq!(
            report.emitted_effect_traits,
            vec!["DbEffect".to_owned(), "NetEffect".to_owned()]
        );
        assert!(report.zero_dyn_dispatch_verified);
        assert!(report.call_graph_sound);

        let vm_run = spine_run_source("chain.gift", src, "pure_entry")
            .expect("pure entry must execute on Stage 6B VM");
        assert_eq!(vm_run.value, gift_v1_frontend::vm_full_compiler::VmVal::Int(42));
        assert!(vm_run.fuel_used <= vm_run.wcf_upper);
    }

    #[test]
    fn detects_dyn_dispatch_and_accepts_static_evidence_in_raw_rust_helper() {
        let clean_rs = r#"
            #![forbid(unsafe_code)]
            // Comment mentioning dyn Trait is ignored
            pub trait DbEffect {
                fn evidence_tag(&self) -> u64;
            }
            pub fn charge<E: DbEffect>(x: i128, eff: &mut E) -> i128 {
                let _ = eff.evidence_tag();
                x
            }
        "#;
        assert!(verify_zero_dyn_dispatch(clean_rs));

        let dyn_rs = r#"
            #![forbid(unsafe_code)]
            pub fn bad_charge(x: i128, eff: &mut dyn DbEffect) -> i128 {
                let _ = eff;
                x
            }
        "#;
        assert!(!verify_zero_dyn_dispatch(dyn_rs));
    }

    #[test]
    fn soundness_suite_passes_all_14_positive_and_negative_scenarios() {
        let verified_count =
            run_effect_row_soundness_suite().expect("all 14 effect-row scenarios must pass");
        assert!(verified_count >= 12);
        assert_eq!(verified_count, 14);
    }

    #[test]
    fn effectful_live_rustc_differential_batch_passes_25_of_25_bit_exact_zero_warnings() {
        let report = run_effectful_live_rustc_differential_batch(0xD67_EFF1, 25);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "expected zero rustc -D warnings or errors, got: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "expected zero parity mismatches, got: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 25);
        assert_eq!(report.bit_exact_matches, 25);
    }

    #[test]
    fn effectful_live_rustc_differential_batch_is_deterministic_and_handles_zero_cases() {
        let empty = run_effectful_live_rustc_differential_batch(0xD67_EFF1, 0);
        assert_eq!(empty.cases_compiled, 0);
        assert_eq!(empty.bit_exact_matches, 0);
        assert!(empty.rustc_warnings_or_errors.is_empty());
        assert!(empty.parity_mismatches.is_empty());

        let mut rng_a = SplitMix64::new(0xD67_EFF2);
        let mut rng_b = SplitMix64::new(0xD67_EFF2);
        let case_a = generate_effectful_diff_case(2, 0xD67_EFF2, &mut rng_a);
        let case_b = generate_effectful_diff_case(2, 0xD67_EFF2, &mut rng_b);
        assert_eq!(case_a, case_b);
        assert_eq!(case_a.effects.len(), 3);

        let secondary = run_effectful_live_rustc_differential_batch(0xD67_EFF2, 6);
        assert!(
            secondary.rustc_warnings_or_errors.is_empty(),
            "secondary batch warnings/errors: {:?}",
            secondary.rustc_warnings_or_errors
        );
        assert!(
            secondary.parity_mismatches.is_empty(),
            "secondary batch parity mismatches: {:?}",
            secondary.parity_mismatches
        );
        assert_eq!(secondary.cases_compiled, 6);
        assert_eq!(secondary.bit_exact_matches, 6);
    }

    #[test]
    fn synthesized_static_evidence_harness_covers_all_emitted_traits_with_zero_dyn() {
        let traits = vec![
            "AuditEffect".to_owned(),
            "ClockEffect".to_owned(),
            "DbEffect".to_owned(),
            "NetEffect".to_owned(),
        ];
        let impls = synthesize_static_evidence_impls(&traits);
        assert!(impls.contains("pub struct StaticEvidence;"));
        for tr in &traits {
            assert!(
                impls.contains(&format!("impl {tr} for StaticEvidence")),
                "missing impl for {tr}"
            );
        }
        assert!(verify_zero_dyn_dispatch(&impls));
    }
}
