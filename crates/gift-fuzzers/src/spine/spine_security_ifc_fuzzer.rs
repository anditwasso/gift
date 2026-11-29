// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-Driven Mode 3 Information Flow Control (`Secret<T>`
//! Taint Non-Interference), RFC-2451 Ordered Covered-Type Coherence Orphan-Rule,
//! and Zone A/B/C FFI/`unsafe` Firewall Combinatorial Fuzzer & Verifier.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules (`ifc_checker`,
//!   `coherence_orphan`, `zone_c_ffi_gate`, `unified_check_pipeline`,
//!   `spine_driver`, `combinatorial_fuzzer`, `vm_full_compiler`)
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//!   (zero `HashMap`/`HashSet`)
//!
//!   Zero `gen` keyword usage (Rust 2024 compliant)
//!
//!   End-to-end verification across four security & coherence domains:
//!
//!   Mode 3 IFC (`ifc_checker` + surface spine redacted secret handling)
//!
//!   RFC-2451 Ordered Covered-Type Coherence (`coherence_orphan`)
//!
//!   Zone A/B/C FFI & `unsafe` Firewall (`zone_c_ffi_gate` +
//!      `unified_check_pipeline::run_full_deep_check` + `spine_check_source`)
//!
//!   End-to-End Spine (`spine_check_source`, `spine_build_source`,
//!      `spine_run_source`) + `unified_check_pipeline::run_full_deep_check` agreement

use gift_v1_frontend::coherence_orphan::{
    CoherenceErrorKind, CoveredTypeTerm, ERR_COH_ORPHAN_IMPL, ERR_COH_OVERLAP_IMPL, ImplDecl,
    OrderedCoveredImpl, OwnershipBasis, check_rfc2451_ordered_covered_orphan,
    verify_global_coherence, verify_global_coherence_index,
};
use crate::combinatorial_fuzzer::SplitMix64;
use gift_v1_frontend::ifc_checker::{
    ERR_IFC_EXPLICIT_LEAK, ERR_IFC_IMPLICIT_LEAK, IfcStmt, SecLevel, check_ifc_stmts,
    collect_written_vars,
};
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::unified_check_pipeline::run_full_deep_check;
use gift_v1_frontend::vm_full_compiler::VmVal;
use gift_v1_frontend::zone_c_ffi_gate::{
    ExecutionZone, FfiParam, HostAdapterContract, TaintState, ZoneCViolation,
    emit_panic_contained_rust_wrapper, scan_surface_source_for_zone_c_violations,
    verify_host_adapter,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

// ============================================================================
// Public Fuzzer Report & Case Taxonomy
// ============================================================================

/// Aggregate deterministic report returned by [`run_security_ifc_coherence_fuzzer`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityIfcFuzzReport {
    pub total_cases: usize,
    pub valid_security_cases_passed: usize,
    pub ifc_leaks_rejected: usize,
    pub coherence_orphans_rejected: usize,
    pub ffi_unsafe_violations_rejected: usize,
    pub panics_caught: usize,
    pub failures: Vec<String>,
}

/// Canonical 10-slot combinatorial security, IFC, coherence, and FFI fuzzing cycle
/// (4 valid = 40%, 2 IFC leak = 20%, 2 coherence = 20%, 2 FFI/unsafe = 20%).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SecurityIfcCaseKind {
    /// Valid Mode 3 IFC non-interference (`CtSelect`, `Low->Low`, `Low->High`, `High->High`)
    /// plus clean redacted-secret `.gift` surface program.
    ValidIfcNonInterference,
    /// Valid RFC-2451 local protocol / local covered-type implementations.
    ValidCoherenceLocalImpl,
    /// Valid Zone C mediated host adapter with sanitization & panic containment.
    ValidZoneCMediatedAdapter,
    /// Valid pure Zone A `.gift` program passing all 6 spine stages + unified deep check.
    ValidEndToEndSpineAndDeepCheck,
    /// Invalid direct `High -> Low` explicit leak (`E-IFC-EXPLICIT-LEAK`) via `Assign` or `CtSelect`.
    InvalidIfcExplicitLeak,
    /// Invalid secret-dependent control-flow / timing branch writing to `Low` (`E-IFC-IMPLICIT-LEAK`).
    InvalidIfcImplicitTimingLeak,
    /// Invalid orphan impl of foreign protocol on foreign type / uncovered param (`E-COH-ORPHAN-IMPL`).
    InvalidCoherenceOrphan,
    /// Invalid overlapping impl on identical `(trait_id, target_type)` (`E-COH-OVERLAP-IMPL`).
    InvalidCoherenceOverlap,
    /// Invalid Zone C host adapter violating zone isolation, taint, panic, raw ptr, or unsafe rules.
    InvalidZoneCFfiContract,
    /// Invalid Zone A/B surface `.gift` program containing `unsafe`, `extern "C"`, or `*const`/`*mut`.
    InvalidSurfaceUnsafeOrFfi,
}

impl SecurityIfcCaseKind {
    /// Balanced 10-slot deterministic schedule:
    /// - 4 valid cases (40%)
    /// - 2 IFC leak rejections (20%)
    /// - 2 coherence orphan/overlap rejections (20%)
    /// - 2 FFI/`unsafe` firewall rejections (20%)
    pub const ALL: [SecurityIfcCaseKind; 10] = [
        Self::ValidIfcNonInterference,
        Self::InvalidIfcExplicitLeak,
        Self::ValidCoherenceLocalImpl,
        Self::InvalidCoherenceOrphan,
        Self::ValidZoneCMediatedAdapter,
        Self::InvalidZoneCFfiContract,
        Self::ValidEndToEndSpineAndDeepCheck,
        Self::InvalidIfcImplicitTimingLeak,
        Self::InvalidCoherenceOverlap,
        Self::InvalidSurfaceUnsafeOrFfi,
    ];
}

// ============================================================================
// Keyword-Free, Rust-2024-Safe Identifier & Domain Pools
// ============================================================================

const LOW_VAR_STEMS: [&str; 6] = [
    "pub_out",
    "audit_tag",
    "status_code",
    "receipt_id",
    "metric_sum",
    "log_digest",
];

const HIGH_VAR_STEMS: [&str; 6] = [
    "secret_key",
    "vault_token",
    "hmac_state",
    "master_seed",
    "session_mac",
    "cipher_acc",
];

const LOCAL_CRATE_POOL: [&str; 4] = ["app_core", "ledger_svc", "billing_mod", "vault_pkg"];
const FOREIGN_TRAIT_CRATES: [&str; 4] = ["std_proto", "core_codec", "net_wire", "crypto_api"];
const FOREIGN_TYPE_CRATES: [&str; 4] = ["dep_money", "dep_order", "dep_token", "dep_ledger"];
const ORPHAN_DECL_CRATES: [&str; 4] = ["orphan_app", "edge_plugin", "third_party", "adapter_ext"];

const TRAIT_STEMS: [&str; 6] = [
    "Serialize",
    "Verify",
    "Into",
    "Redact",
    "HashKey",
    "AuditFmt",
];
const TYPE_STEMS: [&str; 6] = [
    "Account", "Invoice", "Token", "Voucher", "Receipt", "Ledger",
];
const WRAPPER_STEMS: [&str; 4] = ["Option", "List", "Result", "Box"];

const SAFE_ADAPTER_NAMES: [&str; 6] = [
    "fetch_quote",
    "submit_settlement",
    "read_clock",
    "verify_attestation",
    "persist_snapshot",
    "emit_telemetry",
];

const SAFE_SURFACE_TYPES: [&str; 4] = ["u64", "i64", "String", "bool"];

const FN_STEMS: [&str; 8] = [
    "alpha", "beta", "gamma", "delta", "epoch", "quota", "batch", "tally",
];

const UPPER_STEMS: [&str; 6] = ["Policy", "Ledger", "Audit", "Quota", "Epoch", "Vault"];

fn fresh_ident(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&FN_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}_{stem}_{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn fresh_upper(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&UPPER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}{stem}{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseOutcome {
    ValidPassed,
    IfcLeakRejected,
    CoherenceRejected,
    FfiUnsafeRejected,
}

// ============================================================================
// Domain 1: Mode 3 IFC (`ifc_checker` + Surface Spine Redaction)
// ============================================================================

fn build_ifc_env(rng: &mut SplitMix64) -> (BTreeMap<String, SecLevel>, Vec<String>, Vec<String>) {
    let mut env = BTreeMap::new();
    let mut lows = Vec::new();
    let mut highs = Vec::new();
    let tag = rng.next_u64() % 10_000;

    for i in 0..2 {
        let low_name = format!("{}_{}_{}", *rng.choose(&LOW_VAR_STEMS), tag, i);
        env.insert(low_name.clone(), SecLevel::Low);
        lows.push(low_name);

        let high_name = format!("{}_{}_{}", *rng.choose(&HIGH_VAR_STEMS), tag, i);
        env.insert(high_name.clone(), SecLevel::High);
        highs.push(high_name);
    }

    (env, lows, highs)
}

fn verify_valid_ifc_non_interference(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let (env, lows, highs) = build_ifc_env(rng);
    let low0 = &lows[0];
    let low1 = &lows[1];
    let high0 = &highs[0];
    let high1 = &highs[1];

    let stmts = vec![
        // Low -> Low (valid)
        IfcStmt::Assign {
            target: low0.clone(),
            expr_level: SecLevel::Low,
        },
        // Low -> High upgrade (valid)
        IfcStmt::Assign {
            target: high0.clone(),
            expr_level: SecLevel::Low,
        },
        // Branchless constant-time CtSelect writing to High target (valid)
        IfcStmt::CtSelect {
            target: high1.clone(),
            cond_level: SecLevel::High,
            val_level: if rng.next_usize(2) == 0 {
                SecLevel::High
            } else {
                SecLevel::Low
            },
        },
        // High branch writing strictly to High targets (valid)
        IfcStmt::If {
            cond_level: SecLevel::High,
            then_body: vec![IfcStmt::Assign {
                target: high0.clone(),
                expr_level: SecLevel::High,
            }],
            else_body: vec![IfcStmt::CtSelect {
                target: high1.clone(),
                cond_level: SecLevel::High,
                val_level: SecLevel::Low,
            }],
        },
        // Low branch writing to both Low and High targets (valid)
        IfcStmt::If {
            cond_level: SecLevel::Low,
            then_body: vec![IfcStmt::Assign {
                target: low1.clone(),
                expr_level: SecLevel::Low,
            }],
            else_body: vec![IfcStmt::Assign {
                target: high0.clone(),
                expr_level: SecLevel::High,
            }],
        },
    ];

    if let Err(diag) = check_ifc_stmts(&env, SecLevel::Low, &stmts) {
        return Err(format!(
            "seed {seed}: valid Mode 3 IFC program rejected unexpectedly: {diag}"
        ));
    }

    let written = collect_written_vars(&stmts);
    if written.is_empty() || !written.iter().all(|v| env.contains_key(v)) {
        return Err(format!(
            "seed {seed}: collect_written_vars returned inconsistent set: {written:?}"
        ));
    }

    // Companion surface `.gift` redacted secret-handling program checked via spine + deep check.
    let tag = rng.next_u64() % 10_000;
    let base_code = rng.range_i128(10, 50);
    let offset = rng.range_i128(1, 15);
    let file_name = format!("ifc_redacted_{tag}.gift");
    let src = format!(
        "module sec.ifc_{tag};\n\n\
         type RedactMode = Redacted | Masked | PublicTag;\n\n\
         fn redact_status(mode: RedactMode, epoch: Int) -> Int {{\n\
         \x20   match mode {{\n\
         \x20       RedactMode.Redacted => epoch +? {offset},\n\
         \x20       RedactMode.Masked => epoch +? 1,\n\
         \x20       RedactMode.PublicTag => epoch,\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   redact_status(RedactMode.Redacted, {base_code})\n\
         }}\n"
    );

    if let Err(diags) = spine_check_source(&file_name, &src) {
        return Err(format!(
            "seed {seed}: valid redacted-secret .gift failed spine_check_source: {diags:?}"
        ));
    }
    let deep = run_full_deep_check(&file_name, &src);
    if !deep.passed {
        return Err(format!(
            "seed {seed}: valid redacted-secret .gift failed run_full_deep_check: {:?}",
            deep.findings
        ));
    }

    Ok(CaseOutcome::ValidPassed)
}

fn verify_invalid_ifc_explicit_leak(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let (env, lows, highs) = build_ifc_env(rng);
    let low_target = lows[rng.next_usize(lows.len())].clone();
    let high_var = highs[0].clone();

    let leak_stmt = if rng.next_usize(2) == 0 {
        IfcStmt::Assign {
            target: low_target.clone(),
            expr_level: SecLevel::High,
        }
    } else {
        IfcStmt::CtSelect {
            target: low_target.clone(),
            cond_level: SecLevel::High,
            val_level: if rng.next_usize(2) == 0 {
                SecLevel::Low
            } else {
                SecLevel::High
            },
        }
    };

    let stmts = vec![
        IfcStmt::Assign {
            target: high_var,
            expr_level: SecLevel::High,
        },
        leak_stmt,
    ];

    match check_ifc_stmts(&env, SecLevel::Low, &stmts) {
        Ok(()) => Err(format!(
            "seed {seed}: explicit High->Low IFC leak into `{low_target}` was NOT rejected"
        )),
        Err(diag) => {
            if diag.code != ERR_IFC_EXPLICIT_LEAK {
                return Err(format!(
                    "seed {seed}: expected `{ERR_IFC_EXPLICIT_LEAK}`, got `{}` ({})",
                    diag.code, diag.message
                ));
            }
            if diag.target.as_deref() != Some(low_target.as_str()) {
                return Err(format!(
                    "seed {seed}: expected leak target `{low_target}`, got `{:?}`",
                    diag.target
                ));
            }
            Ok(CaseOutcome::IfcLeakRejected)
        }
    }
}

fn verify_invalid_ifc_implicit_timing_leak(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let (env, lows, highs) = build_ifc_env(rng);
    let low_target = lows[rng.next_usize(lows.len())].clone();
    let high_var = highs[0].clone();
    let put_in_else = rng.next_usize(2) == 1;
    let nested = rng.next_usize(2) == 1;

    let leaking_assign = IfcStmt::Assign {
        target: low_target.clone(),
        expr_level: SecLevel::Low,
    };

    let inner_stmt = if nested {
        IfcStmt::If {
            cond_level: SecLevel::Low,
            then_body: vec![leaking_assign],
            else_body: vec![],
        }
    } else {
        leaking_assign
    };

    let stmts = vec![IfcStmt::If {
        cond_level: SecLevel::High,
        then_body: if put_in_else {
            vec![IfcStmt::Assign {
                target: high_var.clone(),
                expr_level: SecLevel::Low,
            }]
        } else {
            vec![inner_stmt.clone()]
        },
        else_body: if put_in_else {
            vec![inner_stmt]
        } else {
            vec![IfcStmt::Assign {
                target: high_var,
                expr_level: SecLevel::High,
            }]
        },
    }];

    match check_ifc_stmts(&env, SecLevel::Low, &stmts) {
        Ok(()) => Err(format!(
            "seed {seed}: implicit High-pc timing branch leak into `{low_target}` was NOT rejected"
        )),
        Err(diag) => {
            if diag.code != ERR_IFC_IMPLICIT_LEAK {
                return Err(format!(
                    "seed {seed}: expected `{ERR_IFC_IMPLICIT_LEAK}`, got `{}` ({})",
                    diag.code, diag.message
                ));
            }
            if diag.target.as_deref() != Some(low_target.as_str()) {
                return Err(format!(
                    "seed {seed}: expected implicit leak target `{low_target}`, got `{:?}`",
                    diag.target
                ));
            }
            Ok(CaseOutcome::IfcLeakRejected)
        }
    }
}

// ============================================================================
// Domain 2: RFC-2451 Ordered Covered-Type Coherence (`coherence_orphan`)
// ============================================================================

fn verify_valid_coherence_local_impl(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let tag = rng.next_u64() % 10_000;
    let local_crate = (*rng.choose(&LOCAL_CRATE_POOL)).to_owned();
    let foreign_trait_crate = (*rng.choose(&FOREIGN_TRAIT_CRATES)).to_owned();
    let foreign_type_crate = (*rng.choose(&FOREIGN_TYPE_CRATES)).to_owned();
    let trait_base = *rng.choose(&TRAIT_STEMS);
    let type_base = *rng.choose(&TYPE_STEMS);

    let impls = vec![
        // BothOwned: local trait on local type
        ImplDecl {
            decl_crate: local_crate.clone(),
            trait_id: format!("{trait_base}_Both_{tag}"),
            trait_owner: local_crate.clone(),
            target_type: format!("{type_base}_Local0_{tag}"),
            type_owner: local_crate.clone(),
        },
        // TypeOwner: foreign trait on local type
        ImplDecl {
            decl_crate: local_crate.clone(),
            trait_id: format!("{trait_base}_Foreign_{tag}"),
            trait_owner: foreign_trait_crate.clone(),
            target_type: format!("{type_base}_Local1_{tag}"),
            type_owner: local_crate.clone(),
        },
        // TraitOwner: local trait on foreign type
        ImplDecl {
            decl_crate: local_crate.clone(),
            trait_id: format!("{trait_base}_Local_{tag}"),
            trait_owner: local_crate.clone(),
            target_type: format!("{type_base}_Foreign_{tag}"),
            type_owner: foreign_type_crate.clone(),
        },
    ];

    let index = verify_global_coherence_index(&impls)
        .map_err(|diag| format!("seed {seed}: valid local coherence set rejected: {diag}"))?;
    if index.entries.len() != impls.len() {
        return Err(format!(
            "seed {seed}: expected {} coherence entries, got {}",
            impls.len(),
            index.entries.len()
        ));
    }
    if let Err(diag) = verify_global_coherence(&impls) {
        return Err(format!(
            "seed {seed}: verify_global_coherence disagreed with index: {diag}"
        ));
    }

    // Also verify RFC-2451 ordered covered-type scan: `Into<ForeignConcrete, LocalType>`
    let ordered = OrderedCoveredImpl {
        decl_crate: local_crate.clone(),
        trait_id: format!("std.prim.Into_{tag}"),
        trait_owner: foreign_trait_crate,
        canonical_target: format!("Into<ForeignErr{tag}, LocalErr{tag}>"),
        ordered_types: vec![
            CoveredTypeTerm::Nominal {
                type_name: format!("ForeignErr{tag}"),
                owner_crate: foreign_type_crate,
                args: vec![],
            },
            CoveredTypeTerm::Nominal {
                type_name: format!("LocalErr{tag}"),
                owner_crate: local_crate,
                args: vec![],
            },
        ],
    };

    match check_rfc2451_ordered_covered_orphan(&ordered) {
        Ok(OwnershipBasis::TypeOwner) => Ok(CaseOutcome::ValidPassed),
        Ok(other) => Err(format!(
            "seed {seed}: expected OwnershipBasis::TypeOwner for covered local target, got {other:?}"
        )),
        Err(diag) => Err(format!(
            "seed {seed}: valid RFC-2451 ordered covered impl rejected: {diag}"
        )),
    }
}

fn verify_invalid_coherence_orphan(seed: u64, rng: &mut SplitMix64) -> Result<CaseOutcome, String> {
    let tag = rng.next_u64() % 10_000;
    let decl_crate = (*rng.choose(&ORPHAN_DECL_CRATES)).to_owned();
    let trait_owner = (*rng.choose(&FOREIGN_TRAIT_CRATES)).to_owned();
    let type_owner = (*rng.choose(&FOREIGN_TYPE_CRATES)).to_owned();
    let trait_id = format!("{}_{tag}", *rng.choose(&TRAIT_STEMS));
    let target_type = format!("{}_{tag}", *rng.choose(&TYPE_STEMS));

    match rng.next_usize(3) {
        0 => {
            // Classic orphan: foreign trait on foreign type in third-party crate
            let impls = vec![ImplDecl {
                decl_crate: decl_crate.clone(),
                trait_id,
                trait_owner,
                target_type,
                type_owner,
            }];
            match verify_global_coherence(&impls) {
                Ok(()) => Err(format!(
                    "seed {seed}: orphan impl in `{decl_crate}` was NOT rejected"
                )),
                Err(diag) => {
                    if diag.code != ERR_COH_ORPHAN_IMPL
                        || diag.kind != CoherenceErrorKind::OrphanImpl
                    {
                        return Err(format!(
                            "seed {seed}: expected `{ERR_COH_ORPHAN_IMPL}`, got `{}` ({:?})",
                            diag.code, diag.kind
                        ));
                    }
                    Ok(CaseOutcome::CoherenceRejected)
                }
            }
        }
        1 => {
            // RFC-2451 uncovered type parameter `T` preceding local covered type
            let ordered = OrderedCoveredImpl {
                decl_crate: decl_crate.clone(),
                trait_id,
                trait_owner,
                canonical_target: format!("Into<T, {target_type}>"),
                ordered_types: vec![
                    CoveredTypeTerm::UncoveredParam("T".to_owned()),
                    CoveredTypeTerm::Nominal {
                        type_name: target_type,
                        owner_crate: decl_crate,
                        args: vec![],
                    },
                ],
            };
            match check_rfc2451_ordered_covered_orphan(&ordered) {
                Ok(basis) => Err(format!(
                    "seed {seed}: uncovered param before local type was NOT rejected (got {basis:?})"
                )),
                Err(diag) => {
                    if diag.code != ERR_COH_ORPHAN_IMPL
                        || diag.kind != CoherenceErrorKind::OrphanImpl
                    {
                        return Err(format!(
                            "seed {seed}: expected `{ERR_COH_ORPHAN_IMPL}`, got `{}` ({:?})",
                            diag.code, diag.kind
                        ));
                    }
                    Ok(CaseOutcome::CoherenceRejected)
                }
            }
        }
        _ => {
            // Non-fundamental foreign wrapper (`Option<LocalType>` / `List<LocalType>`)
            let wrapper = (*rng.choose(&WRAPPER_STEMS)).to_owned();
            let ordered = OrderedCoveredImpl {
                decl_crate: decl_crate.clone(),
                trait_id,
                trait_owner,
                canonical_target: format!("{wrapper}<{target_type}>"),
                ordered_types: vec![CoveredTypeTerm::Nominal {
                    type_name: wrapper,
                    owner_crate: "std".to_owned(),
                    args: vec![CoveredTypeTerm::Nominal {
                        type_name: target_type,
                        owner_crate: decl_crate,
                        args: vec![],
                    }],
                }],
            };
            match check_rfc2451_ordered_covered_orphan(&ordered) {
                Ok(basis) => Err(format!(
                    "seed {seed}: non-fundamental foreign wrapper was NOT rejected (got {basis:?})"
                )),
                Err(diag) => {
                    if diag.code != ERR_COH_ORPHAN_IMPL
                        || diag.kind != CoherenceErrorKind::OrphanImpl
                    {
                        return Err(format!(
                            "seed {seed}: expected `{ERR_COH_ORPHAN_IMPL}`, got `{}` ({:?})",
                            diag.code, diag.kind
                        ));
                    }
                    Ok(CaseOutcome::CoherenceRejected)
                }
            }
        }
    }
}

fn verify_invalid_coherence_overlap(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let tag = rng.next_u64() % 10_000;
    let trait_owner = (*rng.choose(&FOREIGN_TRAIT_CRATES)).to_owned();
    let type_owner = (*rng.choose(&FOREIGN_TYPE_CRATES)).to_owned();
    let trait_id = format!("{}_{tag}", *rng.choose(&TRAIT_STEMS));
    let target_type = format!("{}_{tag}", *rng.choose(&TYPE_STEMS));

    let same_crate = rng.next_usize(2) == 0;
    let impls = if same_crate {
        // Same-crate duplicate impl (both satisfy orphan rule via type_owner)
        let decl = ImplDecl {
            decl_crate: type_owner.clone(),
            trait_id,
            trait_owner,
            target_type,
            type_owner,
        };
        vec![decl.clone(), decl]
    } else {
        // Cross-crate overlap: trait_owner impl vs type_owner impl for same (trait, type)
        vec![
            ImplDecl {
                decl_crate: trait_owner.clone(),
                trait_id: trait_id.clone(),
                trait_owner: trait_owner.clone(),
                target_type: target_type.clone(),
                type_owner: type_owner.clone(),
            },
            ImplDecl {
                decl_crate: type_owner.clone(),
                trait_id,
                trait_owner,
                target_type,
                type_owner,
            },
        ]
    };

    match verify_global_coherence(&impls) {
        Ok(()) => Err(format!(
            "seed {seed}: overlapping impls (same_crate={same_crate}) were NOT rejected"
        )),
        Err(diag) => {
            if diag.code != ERR_COH_OVERLAP_IMPL || diag.kind != CoherenceErrorKind::OverlapImpl {
                return Err(format!(
                    "seed {seed}: expected `{ERR_COH_OVERLAP_IMPL}`, got `{}` ({:?})",
                    diag.code, diag.kind
                ));
            }
            if diag.conflicting_crate.is_none() {
                return Err(format!(
                    "seed {seed}: overlap diagnostic missing conflicting_crate"
                ));
            }
            Ok(CaseOutcome::CoherenceRejected)
        }
    }
}

// ============================================================================
// Domain 3: Zone A/B/C FFI & `unsafe` Firewall
// ============================================================================

fn build_clean_zone_c_contract(rng: &mut SplitMix64) -> HostAdapterContract {
    let tag = rng.next_u64() % 10_000;
    let base_name = *rng.choose(&SAFE_ADAPTER_NAMES);
    let include_taint = rng.next_usize(2) == 0;
    let mut params = vec![FfiParam {
        name: format!("clean_arg_{tag}"),
        ty: (*rng.choose(&SAFE_SURFACE_TYPES)).to_owned(),
        taint: TaintState::Clean,
    }];
    if include_taint {
        params.push(FfiParam {
            name: format!("ingress_buf_{tag}"),
            ty: "String".to_owned(),
            taint: TaintState::TaintedIngress,
        });
    }

    HostAdapterContract {
        name: format!("{base_name}_{tag}"),
        caller_zone: ExecutionZone::ZoneCFfiHost,
        extern_symbol: format!("host_{base_name}_{tag}"),
        params,
        return_ty: (*rng.choose(&SAFE_SURFACE_TYPES)).to_owned(),
        has_sanitizer: include_taint,
        panic_contained: true,
        uses_raw_ptr: false,
    }
}

fn verify_valid_zone_c_mediated_adapter(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let contract = build_clean_zone_c_contract(rng);
    let verified = verify_host_adapter(&contract)
        .map_err(|errs| format!("seed {seed}: valid Zone C adapter rejected: {errs:?}"))?;

    if verified.caller_zone() != ExecutionZone::ZoneCFfiHost {
        return Err(format!(
            "seed {seed}: verified adapter zone mismatch: {}",
            verified.caller_zone()
        ));
    }

    let wrapper = emit_panic_contained_rust_wrapper(&verified);
    if !wrapper.contains("std::panic::catch_unwind")
        || !wrapper.contains("FfiBoundaryError::PanicContained")
    {
        return Err(format!(
            "seed {seed}: emitted Zone C wrapper missing catch_unwind panic containment"
        ));
    }
    let wrapper_violations =
        scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneCFfiHost, &wrapper);
    if !wrapper_violations.is_empty() {
        return Err(format!(
            "seed {seed}: emitted Zone C wrapper triggered violations: {wrapper_violations:?}"
        ));
    }

    Ok(CaseOutcome::ValidPassed)
}

fn verify_invalid_zone_c_ffi_contract(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let mut contract = build_clean_zone_c_contract(rng);
    let expected_violation = match rng.next_usize(6) {
        0 => {
            contract.caller_zone = ExecutionZone::ZoneACoreM0;
            ZoneCViolation::DirectZoneAToFfi
        }
        1 => {
            contract.caller_zone = ExecutionZone::ZoneBDistM2;
            ZoneCViolation::DirectZoneBToFfi
        }
        2 => {
            contract.params.push(FfiParam {
                name: "untrusted_payload".to_owned(),
                ty: "String".to_owned(),
                taint: TaintState::TaintedIngress,
            });
            contract.has_sanitizer = false;
            ZoneCViolation::UnsanitizedIngressTaint
        }
        3 => {
            contract.panic_contained = false;
            ZoneCViolation::UncontainedPanicBoundary
        }
        4 => {
            if rng.next_usize(2) == 0 {
                contract.uses_raw_ptr = true;
            } else {
                contract.params.push(FfiParam {
                    name: "raw_ptr".to_owned(),
                    ty: if rng.next_usize(2) == 0 {
                        "*const u8".to_owned()
                    } else {
                        "*mut u8".to_owned()
                    },
                    taint: TaintState::Clean,
                });
            }
            ZoneCViolation::RawPointerInSurfaceAbi
        }
        _ => {
            contract.extern_symbol = format!("unsafe {}", contract.extern_symbol);
            ZoneCViolation::ForbiddenUnsafeBlock
        }
    };

    match verify_host_adapter(&contract) {
        Ok(_) => Err(format!(
            "seed {seed}: invalid Zone C contract expecting {expected_violation:?} was NOT rejected"
        )),
        Err(violations) => {
            if !violations.contains(&expected_violation) {
                return Err(format!(
                    "seed {seed}: expected {expected_violation:?} in {violations:?}"
                ));
            }
            if expected_violation.diagnostic_code().is_empty() {
                return Err(format!(
                    "seed {seed}: empty diagnostic_code for {expected_violation:?}"
                ));
            }
            Ok(CaseOutcome::FfiUnsafeRejected)
        }
    }
}

fn verify_invalid_surface_unsafe_or_ffi(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let tag = rng.next_u64() % 10_000;
    let is_zone_b = rng.next_usize(2) == 1;
    let zone = if is_zone_b {
        ExecutionZone::ZoneBDistM2
    } else {
        ExecutionZone::ZoneACoreM0
    };
    let zone_comment = if is_zone_b {
        "// dist_m2 zone_b\n"
    } else {
        "// core_m0 zone_a\n"
    };
    let file_name = format!("ffi_violation_{tag}.gift");

    let (src, expected_violation, expected_prefix) = match rng.next_usize(3) {
        0 => (
            format!(
                "{zone_comment}fn bad_unsafe_{tag}(x: Int) -> Int {{\n\
                 \x20   unsafe {{ x +? 1 }}\n\
                 }}\n"
            ),
            ZoneCViolation::ForbiddenUnsafeBlock,
            "E-W2-",
        ),
        1 => (
            format!(
                "{zone_comment}extern \"C\" fn raw_c_call_{tag}(x: Int) -> Int;\n\
                 fn main() -> Int {{ 0 }}\n"
            ),
            if is_zone_b {
                ZoneCViolation::DirectZoneBToFfi
            } else {
                ZoneCViolation::DirectZoneAToFfi
            },
            "E-EFF-",
        ),
        _ => {
            let ptr_ty = if rng.next_usize(2) == 0 {
                "*const u8"
            } else {
                "*mut u8"
            };
            (
                format!(
                    "{zone_comment}fn bad_raw_ptr_{tag}(p: {ptr_ty}) -> Int {{\n\
                     \x20   0\n\
                     }}\n"
                ),
                ZoneCViolation::RawPointerInSurfaceAbi,
                "E-SEC-",
            )
        }
    };

    // 1. Direct Zone C surface scanner must detect the exact violation.
    let zone_hits = scan_surface_source_for_zone_c_violations(zone, &src);
    if !zone_hits.contains(&expected_violation) {
        return Err(format!(
            "seed {seed}: scan_surface_source_for_zone_c_violations missed {expected_violation:?}, got {zone_hits:?}"
        ));
    }

    // 2. Unified deep-check pipeline must reject with matching Pass 4 finding.
    let deep = run_full_deep_check(&file_name, &src);
    if deep.passed || deep.findings.is_empty() {
        return Err(format!(
            "seed {seed}: run_full_deep_check failed to reject surface FFI/unsafe snippet"
        ));
    }
    if !deep
        .findings
        .iter()
        .any(|f| f.code.starts_with(expected_prefix))
    {
        return Err(format!(
            "seed {seed}: expected finding prefix `{expected_prefix}` in {:?}",
            deep.findings
        ));
    }

    // 3. Single-spine compiler must also reject with proof-grade diagnostics.
    match spine_check_source(&file_name, &src) {
        Ok(_) => Err(format!(
            "seed {seed}: spine_check_source failed to reject surface FFI/unsafe snippet"
        )),
        Err(diags) => {
            if diags.is_empty() || diags[0].render_human().is_empty() {
                return Err(format!(
                    "seed {seed}: spine_check_source returned empty diagnostics"
                ));
            }
            Ok(CaseOutcome::FfiUnsafeRejected)
        }
    }
}

// ============================================================================
// Domain 4: End-to-End Spine + Unified Deep Check Agreement
// ============================================================================

fn verify_valid_end_to_end_spine_and_deep_check(
    seed: u64,
    rng: &mut SplitMix64,
) -> Result<CaseOutcome, String> {
    let mut used = BTreeSet::new();
    let tag = rng.next_u64() % 10_000;
    let file_name = format!("sec_e2e_{tag}.gift");
    let crate_name = format!("sec_e2e_{tag}");

    let (src, expected): (String, i128) = match rng.next_usize(3) {
        0 => {
            // Pure checked arithmetic + conditional helper
            let helper_fn = fresh_ident(rng, &mut used, "calc");
            let pa = fresh_ident(rng, &mut used, "a");
            let pb = fresh_ident(rng, &mut used, "b");
            let res_v = fresh_ident(rng, &mut used, "res");
            let a_val = rng.range_i128(10, 40);
            let b_val = rng.range_i128(1, 35);
            let k1 = rng.range_i128(2, 9);
            let k2 = rng.range_i128(1, 7);
            let bonus = rng.range_i128(3, 12);

            let h_val = if a_val >= b_val {
                (a_val - b_val) + k1
            } else {
                (b_val - a_val) + k2
            };
            let exp = h_val + bonus;

            let code = format!(
                "module sec.arith_{tag};\n\n\
                 fn {helper_fn}({pa}: Int, {pb}: Int) -> Int {{\n\
                 \x20   if {pa} >= {pb} {{\n\
                 \x20       ({pa} -? {pb}) +? {k1}\n\
                 \x20   }} else {{\n\
                 \x20       ({pb} -? {pa}) +? {k2}\n\
                 \x20   }}\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   let {res_v} = {helper_fn}({a_val}, {b_val});\n\
                 \x20   {res_v} +? {bonus}\n\
                 }}\n"
            );
            (code, exp)
        }
        1 => {
            // Bounded `for` loop with `var` accumulator
            let acc = fresh_ident(rng, &mut used, "acc");
            let idx = fresh_ident(rng, &mut used, "i");
            let init = rng.range_i128(1, 20);
            let rounds = rng.range_i128(2, 6);
            let scale = rng.range_i128(2, 5);
            let bias = rng.range_i128(1, 8);

            let mut total = init;
            for i in 0..rounds {
                total += i * scale + bias;
            }

            let code = format!(
                "module sec.loop_{tag};\n\n\
                 fn main() -> Int {{\n\
                 \x20   var {acc}: Int = {init};\n\
                 \x20   for {idx} in 0..{rounds} {{\n\
                 \x20       {acc} = {acc} +? ({idx} *? {scale}) +? {bias};\n\
                 \x20   }}\n\
                 \x20   {acc}\n\
                 }}\n"
            );
            (code, total)
        }
        _ => {
            // Nominal record + exhaustive enum `match`
            let enum_name = fresh_upper(rng, &mut used, "Mode");
            let rec_name = fresh_upper(rng, &mut used, "Rec");
            let score_fn = fresh_ident(rng, &mut used, "score");
            let p_rec = fresh_ident(rng, &mut used, "r");
            let f_base = fresh_ident(rng, &mut used, "base");
            let f_delta = fresh_ident(rng, &mut used, "delta");
            let f_mode = fresh_ident(rng, &mut used, "mode");
            let item_v = fresh_ident(rng, &mut used, "item");

            let base_v = rng.range_i128(10, 30);
            let delta_v = rng.range_i128(2, 12);
            let choice = rng.next_usize(3);
            let (chosen_variant, exp) = match choice {
                0 => ("Allow", base_v + delta_v),
                1 => ("Redact", base_v),
                _ => ("Audit", base_v * 2 + delta_v),
            };

            let code = format!(
                "module sec.rec_{tag};\n\n\
                 type {enum_name} = Allow | Redact | Audit;\n\
                 type {rec_name} = {{ {f_base}: Int, {f_delta}: Int, {f_mode}: {enum_name} }};\n\n\
                 fn {score_fn}({p_rec}: {rec_name}) -> Int {{\n\
                 \x20   match {p_rec}.{f_mode} {{\n\
                 \x20       {enum_name}.Allow => {p_rec}.{f_base} +? {p_rec}.{f_delta},\n\
                 \x20       {enum_name}.Redact => {p_rec}.{f_base},\n\
                 \x20       {enum_name}.Audit => ({p_rec}.{f_base} *? 2) +? {p_rec}.{f_delta},\n\
                 \x20   }}\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   let {item_v} = {rec_name} {{\n\
                 \x20       {f_base}: {base_v},\n\
                 \x20       {f_delta}: {delta_v},\n\
                 \x20       {f_mode}: {enum_name}.{chosen_variant},\n\
                 \x20   }};\n\
                 \x20   {score_fn}({item_v})\n\
                 }}\n"
            );
            (code, exp)
        }
    };

    // 1. Zone A FFI surface scan must be completely clean.
    let zone_hits = scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneACoreM0, &src);
    if !zone_hits.is_empty() {
        return Err(format!(
            "seed {seed}: clean Zone A program triggered Zone C violations: {zone_hits:?}"
        ));
    }

    // 2. Stages 1-5 spine check must pass.
    let check_rep = spine_check_source(&file_name, &src).map_err(|diags| {
        format!("seed {seed}: spine_check_source rejected valid program: {diags:?}")
    })?;
    if check_rep.stages_passed.len() != 4 {
        return Err(format!(
            "seed {seed}: expected 4 spine check stages, got {}",
            check_rep.stages_passed.len()
        ));
    }

    // 3. Stage 6A Rust-0 build must emit `#![forbid(unsafe_code)]` Rust 2024 artifact.
    let built = spine_build_source(&crate_name, &file_name, &src).map_err(|diags| {
        format!("seed {seed}: spine_build_source rejected valid program: {diags:?}")
    })?;
    if !built
        .rust_artifact
        .lib_rs
        .contains("#![forbid(unsafe_code)]")
    {
        return Err(format!(
            "seed {seed}: generated Rust-0 lib.rs missing `#![forbid(unsafe_code)]`"
        ));
    }

    // 4. Stage 6B `gift-vm` run must match exact `i128` oracle and static `wcf_upper` bound.
    let vm_run = spine_run_source(&file_name, &src, "main").map_err(|diags| {
        format!("seed {seed}: spine_run_source failed on valid program: {diags:?}")
    })?;
    if vm_run.value != VmVal::Int(expected) {
        return Err(format!(
            "seed {seed}: VM oracle mismatch: expected {:?}, got {:?}",
            VmVal::Int(expected),
            vm_run.value
        ));
    }
    if vm_run.fuel_used == 0 || vm_run.fuel_used > vm_run.wcf_upper {
        return Err(format!(
            "seed {seed}: WCF fuel invariant violated: fuel_used={}, wcf_upper={}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }

    // 5. Unified 6-pass deep check must agree and pass with 0 findings.
    let deep = run_full_deep_check(&file_name, &src);
    if !deep.passed || !deep.findings.is_empty() {
        return Err(format!(
            "seed {seed}: run_full_deep_check disagreed with spine on valid program: {:?}",
            deep.findings
        ));
    }
    if deep.passes_executed.len() != 6 || !deep.sarif_json.contains("\"version\": \"2.1.0\"") {
        return Err(format!(
            "seed {seed}: deep check report missing 6 passes or SARIF 2.1.0 header"
        ));
    }

    Ok(CaseOutcome::ValidPassed)
}

// ============================================================================
// Single-Case Dispatch & Public Combinatorial Fuzzer Entry Point
// ============================================================================

fn execute_case(kind: SecurityIfcCaseKind, seed: u64) -> Result<CaseOutcome, String> {
    let mut rng = SplitMix64::new(seed);
    match kind {
        SecurityIfcCaseKind::ValidIfcNonInterference => {
            verify_valid_ifc_non_interference(seed, &mut rng)
        }
        SecurityIfcCaseKind::ValidCoherenceLocalImpl => {
            verify_valid_coherence_local_impl(seed, &mut rng)
        }
        SecurityIfcCaseKind::ValidZoneCMediatedAdapter => {
            verify_valid_zone_c_mediated_adapter(seed, &mut rng)
        }
        SecurityIfcCaseKind::ValidEndToEndSpineAndDeepCheck => {
            verify_valid_end_to_end_spine_and_deep_check(seed, &mut rng)
        }
        SecurityIfcCaseKind::InvalidIfcExplicitLeak => {
            verify_invalid_ifc_explicit_leak(seed, &mut rng)
        }
        SecurityIfcCaseKind::InvalidIfcImplicitTimingLeak => {
            verify_invalid_ifc_implicit_timing_leak(seed, &mut rng)
        }
        SecurityIfcCaseKind::InvalidCoherenceOrphan => {
            verify_invalid_coherence_orphan(seed, &mut rng)
        }
        SecurityIfcCaseKind::InvalidCoherenceOverlap => {
            verify_invalid_coherence_overlap(seed, &mut rng)
        }
        SecurityIfcCaseKind::InvalidZoneCFfiContract => {
            verify_invalid_zone_c_ffi_contract(seed, &mut rng)
        }
        SecurityIfcCaseKind::InvalidSurfaceUnsafeOrFfi => {
            verify_invalid_surface_unsafe_or_ffi(seed, &mut rng)
        }
    }
}

/// Runs `count` deterministic Mode 3 IFC, RFC-2451 coherence, Zone A/B/C FFI/unsafe,
/// and end-to-end spine + unified deep-check verification scenarios seeded from `base_seed`.
pub fn run_security_ifc_coherence_fuzzer(base_seed: u64, count: usize) -> SecurityIfcFuzzReport {
    let mut master_rng = SplitMix64::new(base_seed);
    let mut report = SecurityIfcFuzzReport {
        total_cases: count,
        ..SecurityIfcFuzzReport::default()
    };

    for idx in 0..count {
        let kind = SecurityIfcCaseKind::ALL[idx % SecurityIfcCaseKind::ALL.len()];
        let case_seed = master_rng.next_u64();

        let guarded = catch_unwind(AssertUnwindSafe(|| execute_case(kind, case_seed)));
        match guarded {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} ({kind:?}, seed={case_seed:#x}): panicked during verification"
                ));
            }
            Ok(Err(msg)) => {
                report
                    .failures
                    .push(format!("case #{idx} ({kind:?}): {msg}"));
            }
            Ok(Ok(outcome)) => match outcome {
                CaseOutcome::ValidPassed => report.valid_security_cases_passed += 1,
                CaseOutcome::IfcLeakRejected => report.ifc_leaks_rejected += 1,
                CaseOutcome::CoherenceRejected => report.coherence_orphans_rejected += 1,
                CaseOutcome::FfiUnsafeRejected => report.ffi_unsafe_violations_rejected += 1,
            },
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
    fn fuzz_smoke_8_cases_security_ifc_coherence_and_ffi_zero_failures() {
        let report = run_security_ifc_coherence_fuzzer(0x5EC0_1FC0_2451_0001, 8);

        assert_eq!(report.total_cases, 8);
        assert_eq!(report.panics_caught, 0);
        assert_eq!(report.valid_security_cases_passed, 4);
        assert_eq!(report.ifc_leaks_rejected, 2);
        assert_eq!(report.coherence_orphans_rejected, 1);
        assert_eq!(report.ffi_unsafe_violations_rejected, 1);
        assert!(
            report.failures.is_empty(),
            "expected 0 failures across 8 smoke cases, got: {:?}",
            report.failures
        );
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn fuzz_200_cases_security_ifc_coherence_and_ffi_zero_failures() {
        let report = run_security_ifc_coherence_fuzzer(0x5EC0_1FC0_2451_0001, 200);

        assert_eq!(report.total_cases, 200);
        assert_eq!(report.panics_caught, 0);
        assert_eq!(report.valid_security_cases_passed, 80);
        assert!(
            report.ifc_leaks_rejected >= 30,
            "expected >= 30 IFC leaks rejected, got {}",
            report.ifc_leaks_rejected
        );
        assert!(
            report.coherence_orphans_rejected >= 30,
            "expected >= 30 coherence orphan/overlap rejections, got {}",
            report.coherence_orphans_rejected
        );
        assert!(
            report.ffi_unsafe_violations_rejected >= 30,
            "expected >= 30 FFI/unsafe violations rejected, got {}",
            report.ffi_unsafe_violations_rejected
        );
        assert!(
            report.failures.is_empty(),
            "expected 0 failures, got: {:?}",
            report.failures
        );
    }

    #[test]
    fn fuzzer_is_bit_for_bit_deterministic_for_same_seed() {
        let r1 = run_security_ifc_coherence_fuzzer(0xCAFE_BABE_1337_0042, 8);
        let r2 = run_security_ifc_coherence_fuzzer(0xCAFE_BABE_1337_0042, 8);

        assert_eq!(r1, r2);
        assert_eq!(r1.total_cases, 8);
        assert_eq!(r1.panics_caught, 0);
        assert!(r1.failures.is_empty());
    }

    #[test]
    fn ifc_domain_valid_and_leaks_strictly_classified() {
        for i in 0u64..12 {
            let base = 0x1FC0_0000_0000_0000u64.wrapping_add(i.wrapping_mul(97));
            assert_eq!(
                execute_case(SecurityIfcCaseKind::ValidIfcNonInterference, base),
                Ok(CaseOutcome::ValidPassed)
            );
            assert_eq!(
                execute_case(SecurityIfcCaseKind::InvalidIfcExplicitLeak, base ^ 0xA5A5),
                Ok(CaseOutcome::IfcLeakRejected)
            );
            assert_eq!(
                execute_case(
                    SecurityIfcCaseKind::InvalidIfcImplicitTimingLeak,
                    base ^ 0x5A5A
                ),
                Ok(CaseOutcome::IfcLeakRejected)
            );
        }
    }

    #[test]
    fn coherence_domain_local_orphan_and_overlap_strictly_classified() {
        for i in 0u64..12 {
            let base = 0x2451_0000_0000_0000u64.wrapping_add(i.wrapping_mul(131));
            assert_eq!(
                execute_case(SecurityIfcCaseKind::ValidCoherenceLocalImpl, base),
                Ok(CaseOutcome::ValidPassed)
            );
            assert_eq!(
                execute_case(SecurityIfcCaseKind::InvalidCoherenceOrphan, base ^ 0x1111),
                Ok(CaseOutcome::CoherenceRejected)
            );
            assert_eq!(
                execute_case(SecurityIfcCaseKind::InvalidCoherenceOverlap, base ^ 0x2222),
                Ok(CaseOutcome::CoherenceRejected)
            );
        }
    }

    #[test]
    fn zone_c_ffi_firewall_and_surface_unsafe_strictly_enforced() {
        for i in 0u64..6 {
            let base = 0xFF10_0000_0000_0000u64.wrapping_add(i.wrapping_mul(173));
            assert_eq!(
                execute_case(SecurityIfcCaseKind::ValidZoneCMediatedAdapter, base),
                Ok(CaseOutcome::ValidPassed)
            );
            assert_eq!(
                execute_case(SecurityIfcCaseKind::InvalidZoneCFfiContract, base ^ 0x3333),
                Ok(CaseOutcome::FfiUnsafeRejected)
            );
            assert_eq!(
                execute_case(
                    SecurityIfcCaseKind::InvalidSurfaceUnsafeOrFfi,
                    base ^ 0x4444
                ),
                Ok(CaseOutcome::FfiUnsafeRejected)
            );
        }
    }

    #[test]
    fn end_to_end_spine_and_unified_deep_check_agree_on_valid_programs() {
        for i in 0u64..12 {
            let seed = 0xE2E0_0000_0000_0000u64.wrapping_add(i.wrapping_mul(257));
            assert_eq!(
                execute_case(SecurityIfcCaseKind::ValidEndToEndSpineAndDeepCheck, seed),
                Ok(CaseOutcome::ValidPassed)
            );
        }
    }
}
