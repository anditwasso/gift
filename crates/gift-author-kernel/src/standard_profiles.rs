//! Standard L0 External Sugar Profile Ecosystem (`src/standard_profiles.rs`).
//!
//! Strictly obeys all iron laws:
//! - Zero modifications to `surface.rs` or the closed 5-Primitive M0/M1 L1 kernel.
//! - `zero_ai_inside_compiler: true`, `ai_role: "EXTERNAL_USER_ONLY"`, Rust-Only M1+.
//! - Pure deterministic `BTreeMap`/`BTreeSet` (zero `HashMap`/`HashSet`, zero floats per Axiom A1).
//! - All 5 production-grade domain profiles live strictly outside L1 and expand hygienically
//!   into pure `.gift` surface clauses (`must`, `forbid`, `prefer`) with zero jargon leaks.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use crate::{
    blame::FORBIDDEN_JARGON_TOKENS,
    core_closure_lock::verify_core_closure_lock,
    sugar_profile::{ProfileRegistry, SugarProfile, SugarTemplate},
};

pub use crate::bitemporal_chisholm::{
    standard_bitemporal_4d_profile, standard_chisholm_ctd_profile,
};

pub const STANDARD_PROFILE_SCHEMA: &str = "gift.sugar-profile/1";

pub const PROFILE_ID_BITEMPORAL_4D: &str = "gift/profile/bitemporal-4d/1";
pub const PROFILE_ID_CHISHOLM_CTD: &str = "gift/profile/chisholm-ctd/1";
pub const PROFILE_ID_FINANCIAL_CLEARING: &str = "gift/profile/financial-clearing/1";
pub const PROFILE_ID_COMPLIANCE_APPROVAL: &str = "gift/profile/compliance-approval/1";
pub const PROFILE_ID_DISTRIBUTED_INVENTORY: &str = "gift/profile/distributed-inventory/1";

/// Additional low-level Rust/unsafe/non-deterministic tokens forbidden in L0 SugarProfile templates.
const EXTRA_FORBIDDEN_TEMPLATE_TOKENS: &[&str] = &[
    "unsafe",
    "HashMap",
    "HashSet",
    "std::",
    "unwrap(",
    "expect(",
    "panic!",
    "transmute",
];

/// Floating-point type/value identifiers forbidden under Axiom A1 (strict discrete exact integers).
const FORBIDDEN_A1_FLOAT_IDENTIFIERS: &[&str] = &[
    "f32",
    "f64",
    "float",
    "double",
    "decimal",
    "nan",
    "infinity",
];

/// Deterministic audit report returned by `verify_profile_bundle_hygiene`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileBundleAudit {
    pub schema: String,
    pub profile_count: usize,
    pub template_count: usize,
    pub profile_ids: Vec<String>,
    pub template_owners: BTreeMap<String, String>,
    pub unique_profile_ids: bool,
    pub zero_macro_collisions: bool,
    pub zero_jargon_leaks: bool,
    pub zero_a1_float_violations: bool,
    pub l1_closure_locked: bool,
    pub l1_primitive_count: usize,
    pub zero_ai_inside_compiler: bool,
}

/// Standard L0 external SugarProfile for Financial Clearing & Dual-Control Verification.
/// Desugars hygienically into pure M0/M1 `must`/`forbid` clauses over exact integer amounts.
pub fn standard_financial_clearing_profile() -> SugarProfile {
    let mut templates = BTreeMap::new();
    templates.insert(
        "AmountPositive".to_owned(),
        SugarTemplate {
            params: vec!["amount".to_owned()],
            clause_prefix: "ClearingAmountPositive".to_owned(),
            body_gift: "must ${__clause_prefix}: ${amount} > 0;".to_owned(),
        },
    );
    templates.insert(
        "DualControlClearing".to_owned(),
        SugarTemplate {
            params: vec![
                "maker".to_owned(),
                "checker".to_owned(),
                "amount".to_owned(),
                "limit".to_owned(),
            ],
            clause_prefix: "ClearingDualControl".to_owned(),
            body_gift: concat!(
                "forbid ${__clause_prefix}_SelfApprove: ${maker} == ${checker};\n",
                "forbid ${__clause_prefix}_OverLimit: ${amount} > ${limit};"
            )
            .to_owned(),
        },
    );
    templates.insert(
        "FeeWithinPrincipal".to_owned(),
        SugarTemplate {
            params: vec!["fee".to_owned(), "amount".to_owned()],
            clause_prefix: "ClearingFeeGuard".to_owned(),
            body_gift: concat!(
                "must ${__clause_prefix}_NonNeg: ${fee} >= 0;\n",
                "forbid ${__clause_prefix}_ExceedsPrincipal: ${fee} >= ${amount};"
            )
            .to_owned(),
        },
    );
    templates.insert(
        "SanctionCleared".to_owned(),
        SugarTemplate {
            params: vec!["passed".to_owned()],
            clause_prefix: "ClearingSanction".to_owned(),
            body_gift: "must ${__clause_prefix}: ${passed};".to_owned(),
        },
    );
    SugarProfile {
        schema: STANDARD_PROFILE_SCHEMA.to_owned(),
        profile_id: PROFILE_ID_FINANCIAL_CLEARING.to_owned(),
        revision: "1.0.0".to_owned(),
        templates,
    }
}

/// Standard L0 external SugarProfile for Compliance Approval & Hard-Redline Guardrails.
/// Enforces Rule R3 (hard redlines strictly dominate soft SLA preferences).
pub fn standard_compliance_approval_profile() -> SugarProfile {
    let mut templates = BTreeMap::new();
    templates.insert(
        "SegregationOfDuties".to_owned(),
        SugarTemplate {
            params: vec!["initiator".to_owned(), "reviewer".to_owned()],
            clause_prefix: "ComplianceSod".to_owned(),
            body_gift: "forbid ${__clause_prefix}: ${initiator} == ${reviewer};".to_owned(),
        },
    );
    templates.insert(
        "HardRedlineGate".to_owned(),
        SugarTemplate {
            params: vec![
                "risk_score".to_owned(),
                "threshold".to_owned(),
                "approved_flag".to_owned(),
            ],
            clause_prefix: "ComplianceRedline".to_owned(),
            body_gift: "forbid ${__clause_prefix}_HighRiskBypass: ${risk_score} >= ${threshold} && ${approved_flag};"
                .to_owned(),
        },
    );
    templates.insert(
        "PepEscalationGuard".to_owned(),
        SugarTemplate {
            params: vec![
                "is_pep".to_owned(),
                "risk_score".to_owned(),
                "min_score".to_owned(),
            ],
            clause_prefix: "CompliancePep".to_owned(),
            body_gift: "must ${__clause_prefix}: !${is_pep} || ${risk_score} >= ${min_score};"
                .to_owned(),
        },
    );
    templates.insert(
        "SlaSoftPreference".to_owned(),
        SugarTemplate {
            params: vec![
                "amount".to_owned(),
                "fast_track_cap".to_owned(),
                "weight".to_owned(),
            ],
            clause_prefix: "ComplianceSla".to_owned(),
            body_gift: "prefer ${__clause_prefix} weight ${weight}: ${amount} <= ${fast_track_cap};"
                .to_owned(),
        },
    );
    SugarProfile {
        schema: STANDARD_PROFILE_SCHEMA.to_owned(),
        profile_id: PROFILE_ID_COMPLIANCE_APPROVAL.to_owned(),
        revision: "1.0.0".to_owned(),
        templates,
    }
}

/// Standard L0 external SugarProfile for Distributed Non-Monotonic Inventory Deduction & Fence Locks.
/// Desugars hygienically into exact-integer inventory invariants and monotonic fence epoch checks.
pub fn standard_distributed_inventory_profile() -> SugarProfile {
    let mut templates = BTreeMap::new();
    templates.insert(
        "NonNegativeStock".to_owned(),
        SugarTemplate {
            params: vec!["available".to_owned()],
            clause_prefix: "InventoryNonNeg".to_owned(),
            body_gift: "must ${__clause_prefix}: ${available} >= 0;".to_owned(),
        },
    );
    templates.insert(
        "AtomicDeductionBounds".to_owned(),
        SugarTemplate {
            params: vec![
                "delta".to_owned(),
                "available".to_owned(),
                "max_batch".to_owned(),
            ],
            clause_prefix: "InventoryDeduction".to_owned(),
            body_gift: concat!(
                "forbid ${__clause_prefix}_NonPositiveDelta: ${delta} <= 0;\n",
                "forbid ${__clause_prefix}_ExceedsAvailable: ${delta} > ${available};\n",
                "forbid ${__clause_prefix}_ExceedsBatch: ${delta} > ${max_batch};"
            )
            .to_owned(),
        },
    );
    templates.insert(
        "FenceLockRequired".to_owned(),
        SugarTemplate {
            params: vec![
                "fence_epoch".to_owned(),
                "min_epoch".to_owned(),
                "lock_held".to_owned(),
            ],
            clause_prefix: "InventoryFenceLock".to_owned(),
            body_gift: concat!(
                "must ${__clause_prefix}_Held: ${lock_held};\n",
                "must ${__clause_prefix}_EpochMonotonic: ${fence_epoch} >= ${min_epoch};"
            )
            .to_owned(),
        },
    );
    SugarProfile {
        schema: STANDARD_PROFILE_SCHEMA.to_owned(),
        profile_id: PROFILE_ID_DISTRIBUTED_INVENTORY.to_owned(),
        revision: "1.0.0".to_owned(),
        templates,
    }
}

/// Loads all 5 production-grade standard L0 external SugarProfiles in deterministic canonical order.
pub fn load_standard_profile_bundle() -> Vec<SugarProfile> {
    vec![
        standard_bitemporal_4d_profile(),
        standard_chisholm_ctd_profile(),
        standard_financial_clearing_profile(),
        standard_compliance_approval_profile(),
        standard_distributed_inventory_profile(),
    ]
}

/// Registers the verified standard profile bundle into a `ProfileRegistry`.
pub fn register_standard_profile_bundle(
    registry: &mut ProfileRegistry,
) -> Result<ProfileBundleAudit, String> {
    let bundle = load_standard_profile_bundle();
    let audit = verify_profile_bundle_hygiene(&bundle)?;
    for profile in bundle {
        registry
            .register_profile(profile)
            .map_err(|diag| format!("Failed to register standard profile: {}: {}", diag.code, diag.message))?;
    }
    Ok(audit)
}

/// Checks if a template body or identifier violates Axiom A1 (floating-point literals or types).
fn detect_a1_float_violation(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        // Detect numeric float literal: <digit>.<digit> (ignores record field access like `c.amount`)
        if bytes[i] == b'.'
            && i > 0
            && i + 1 < bytes.len()
            && bytes[i - 1].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
        {
            return Some("floating-point numeric literal".to_owned());
        }
    }

    // Detect forbidden float type/value tokens or scientific notation (e.g. `1e5`, `1e-3`)
    for token in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        if FORBIDDEN_A1_FLOAT_IDENTIFIERS.contains(&lower.as_str()) {
            return Some(format!("forbidden A1 float token `{token}`"));
        }
        // Scientific notation like `1e5` or `10E3`
        if let Some(e_pos) = lower.find('e') {
            let (mantissa, exp) = lower.split_at(e_pos);
            let exp_digits = &exp[1..];
            if !mantissa.is_empty()
                && mantissa.bytes().all(|b| b.is_ascii_digit())
                && !exp_digits.is_empty()
                && exp_digits.bytes().all(|b| b.is_ascii_digit())
            {
                return Some(format!("scientific-notation float literal `{token}`"));
            }
        }
    }
    None
}

/// Checks if text contains any forbidden low-level compiler/Rust jargon token.
fn detect_forbidden_jargon(text: &str) -> Option<&'static str> {
    for &tok in FORBIDDEN_JARGON_TOKENS {
        if text.contains(tok) {
            return Some(tok);
        }
    }
    for &tok in EXTRA_FORBIDDEN_TEMPLATE_TOKENS {
        if text.contains(tok) {
            return Some(tok);
        }
    }
    None
}

/// Deterministically audits an external `SugarProfile` bundle for ecosystem hygiene:
/// 1. Valid schema (`gift.sugar-profile/1`), non-empty IDs/revisions/templates.
/// 2. Globally unique `profile_id` across the bundle.
/// 3. Zero macro/template name collisions and zero `clause_prefix` collisions across profiles.
/// 4. Hygienic `${__clause_prefix}` usage and well-formed unique parameter declarations.
/// 5. Zero forbidden low-level compiler/Rust jargon tokens in templates.
/// 6. Zero Axiom A1 floating-point literals or types in templates.
/// 7. L1 `core_closure_lock` verified 100% pure and intact (5 primitives, zero domain leaks, zero AI).
pub fn verify_profile_bundle_hygiene(
    profiles: &[SugarProfile],
) -> Result<ProfileBundleAudit, String> {
    if profiles.is_empty() {
        return Err("Profile bundle cannot be empty".to_owned());
    }

    // 1. Verify L1 core closure lock remains 100% pure and unmutated
    let closure_report = verify_core_closure_lock().map_err(|errs| {
        format!(
            "L1 core_closure_lock purity check failed: {}",
            errs.join("; ")
        )
    })?;
    if !closure_report.closure_locked
        || closure_report.primitive_count != 5
        || !closure_report.domain_keyword_leaks.is_empty()
        || !closure_report.zero_ai_inside_compiler
    {
        return Err("L1 core_closure_lock is not 100% pure".to_owned());
    }

    let mut seen_profile_ids: BTreeSet<String> = BTreeSet::new();
    let mut template_owners: BTreeMap<String, String> = BTreeMap::new();
    let mut prefix_owners: BTreeMap<String, String> = BTreeMap::new();
    let mut profile_ids: Vec<String> = Vec::with_capacity(profiles.len());

    for profile in profiles {
        if profile.schema != STANDARD_PROFILE_SCHEMA {
            return Err(format!(
                "Invalid schema `{}` for profile `{}`; expected `{STANDARD_PROFILE_SCHEMA}`",
                profile.schema, profile.profile_id
            ));
        }
        if profile.profile_id.trim().is_empty() {
            return Err("Profile ID cannot be empty".to_owned());
        }
        if profile.revision.trim().is_empty() {
            return Err(format!(
                "Profile `{}` revision cannot be empty",
                profile.profile_id
            ));
        }
        if profile.templates.is_empty() {
            return Err(format!(
                "Profile `{}` must declare at least one template",
                profile.profile_id
            ));
        }
        if !seen_profile_ids.insert(profile.profile_id.clone()) {
            return Err(format!(
                "Duplicate profile_id detected in bundle: `{}`",
                profile.profile_id
            ));
        }
        profile_ids.push(profile.profile_id.clone());

        for (template_name, template) in &profile.templates {
            if template_name.trim().is_empty() {
                return Err(format!(
                    "Profile `{}` contains an empty template name",
                    profile.profile_id
                ));
            }
            if let Some(existing_owner) =
                template_owners.insert(template_name.clone(), profile.profile_id.clone())
            {
                return Err(format!(
                    "Macro name collision for `{template_name}` between `{existing_owner}` and `{}`",
                    profile.profile_id
                ));
            }

            if template.clause_prefix.trim().is_empty() {
                return Err(format!(
                    "Template `{}::{template_name}` has empty clause_prefix",
                    profile.profile_id
                ));
            }
            if let Some(existing_prefix_owner) = prefix_owners.insert(
                template.clause_prefix.clone(),
                format!("{}::{template_name}", profile.profile_id),
            ) {
                return Err(format!(
                    "Hygienic clause_prefix collision `{}` between `{existing_prefix_owner}` and `{}::{template_name}`",
                    template.clause_prefix, profile.profile_id
                ));
            }

            if !template.body_gift.contains("${__clause_prefix}") {
                return Err(format!(
                    "Template `{}::{template_name}` is unhygienic: missing `${{__clause_prefix}}`",
                    profile.profile_id
                ));
            }

            // Parameter uniqueness & non-empty checks
            let mut seen_params: BTreeSet<&str> = BTreeSet::new();
            for p in &template.params {
                if p.trim().is_empty() {
                    return Err(format!(
                        "Template `{}::{template_name}` contains an empty parameter name",
                        profile.profile_id
                    ));
                }
                if !seen_params.insert(p.as_str()) {
                    return Err(format!(
                        "Template `{}::{template_name}` has duplicate parameter `{p}`",
                        profile.profile_id
                    ));
                }
                let placeholder = format!("${{{p}}}");
                if !template.body_gift.contains(&placeholder) {
                    return Err(format!(
                        "Template `{}::{template_name}` declares unused parameter `{p}`",
                        profile.profile_id
                    ));
                }
            }

            // Forbidden low-level jargon check
            if let Some(tok) = detect_forbidden_jargon(template_name) {
                return Err(format!(
                    "Template name `{}::{template_name}` contains forbidden low-level jargon `{tok}`",
                    profile.profile_id
                ));
            }
            if let Some(tok) = detect_forbidden_jargon(&template.clause_prefix) {
                return Err(format!(
                    "Template `{}::{template_name}` clause_prefix contains forbidden low-level jargon `{tok}`",
                    profile.profile_id
                ));
            }
            if let Some(tok) = detect_forbidden_jargon(&template.body_gift) {
                return Err(format!(
                    "Template `{}::{template_name}` body contains forbidden low-level jargon `{tok}`",
                    profile.profile_id
                ));
            }

            // Axiom A1 floating-point exclusion check
            if let Some(reason) = detect_a1_float_violation(&template.body_gift) {
                return Err(format!(
                    "Template `{}::{template_name}` violates Axiom A1 (no floats): {reason}",
                    profile.profile_id
                ));
            }
        }
    }

    Ok(ProfileBundleAudit {
        schema: "gift.profile-bundle-audit/1".to_owned(),
        profile_count: profiles.len(),
        template_count: template_owners.len(),
        profile_ids,
        template_owners,
        unique_profile_ids: true,
        zero_macro_collisions: true,
        zero_jargon_leaks: true,
        zero_a1_float_violations: true,
        l1_closure_locked: closure_report.closure_locked,
        l1_primitive_count: closure_report.primitive_count,
        zero_ai_inside_compiler: closure_report.zero_ai_inside_compiler,
    })
}
