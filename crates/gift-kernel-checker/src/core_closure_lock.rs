// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Machine-Checkable 5-Primitive Core Closure Lock (`src/core_closure_lock.rs`).
//!
//! Enforces the C-like minimal control-spine convergence law:
//! - Strictly closes the M0/M1 kernel on 5 irreducible control primitives.
//! - Locks the 5 exclusion boundary axioms (A1-A5) and 6 irreducible rules (R1-R6).
//! - Locks `zero_ai_inside_compiler: true` and `ai_role: "EXTERNAL_USER_ONLY"`.
//! - Provides deterministic machine-checkable validation ensuring zero business-domain
//!   keywords leak into L1 kernel control syntax or primitives.

use std::collections::BTreeSet;
use serde::{Deserialize, Serialize};

/// The 5 irreducible control-structure primitives of the closed M0/M1 Gift kernel.
/// Domain content (finance, compliance, inventory, healthcare, etc.) MUST remain strictly
/// outside this closed control spine (via L0 `.gift` records/enums, external `SugarProfile`
/// macros, and audited `extern capability` escape hatches).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreControlPrimitive {
    /// 1. State & Invariant (discrete finite-domain state carriers + non-compensable hard invariants)
    StateAndInvariant,
    /// 2. Transition & Effect Boundary (legal transitions + explicit effect & authority boundaries)
    TransitionAndEffectBoundary,
    /// 3. Conflict Preservation & Blame (Belnap-Dunn 4-valued bilattice + MUS/MCS exact attribution)
    ConflictPreservationAndBlame,
    /// 4. Causal Dependency & Transitive Invalidation (pos/neg transitive closure + monotonic tombstones)
    CausalDependencyAndInvalidation,
    /// 5. Honest Halting & Sovereignty Escalation (typed UnresolvedHole + metered ResourceLimit + 5-way Verdict)
    HonestHaltingAndSovereignty,
}

impl CoreControlPrimitive {
    pub const fn id(self) -> &'static str {
        match self {
            Self::StateAndInvariant => "state_and_invariant",
            Self::TransitionAndEffectBoundary => "transition_and_effect_boundary",
            Self::ConflictPreservationAndBlame => "conflict_preservation_and_blame",
            Self::CausalDependencyAndInvalidation => "causal_dependency_and_invalidation",
            Self::HonestHaltingAndSovereignty => "honest_halting_and_sovereignty",
        }
    }
}

/// Compile-time fixed array locking the exact 5 irreducible control primitives.
pub const LOCKED_FIVE_PRIMITIVES: [CoreControlPrimitive; 5] = [
    CoreControlPrimitive::StateAndInvariant,
    CoreControlPrimitive::TransitionAndEffectBoundary,
    CoreControlPrimitive::ConflictPreservationAndBlame,
    CoreControlPrimitive::CausalDependencyAndInvalidation,
    CoreControlPrimitive::HonestHaltingAndSovereignty,
];

/// Canonical string IDs of the 5 locked control primitives (synchronized with BOUNDARY_MANIFEST.json).
pub const LOCKED_PRIMITIVE_IDS: [&str; 5] = [
    "state_and_invariant",
    "transition_and_effect_boundary",
    "conflict_preservation_and_blame",
    "causal_dependency_and_invalidation",
    "honest_halting_and_sovereignty",
];

/// Locked Exclusion Boundary Axioms (A1-A5).
pub const LOCKED_EXCLUSION_AXIOMS: [&str; 5] = [
    "A1_NO_CONTINUOUS_STOCHASTIC",
    "A2_NO_IN_STEP_ONTOLOGY_MUTATION",
    "A3_NO_OPEN_PRAGMATICS_OR_GAME_EQUILIBRIA",
    "A4_NO_SELF_VERIFICATION_OR_SELF_AUTH",
    "A5_NO_ILLUSORY_LOSSLESS_INVERSE_FUNCTOR",
];

/// Locked Irreducible Semantic Rules (R1-R6).
pub const LOCKED_IRREDUCIBLE_RULES: [&str; 6] = [
    "R1_NON_COLLAPSE",
    "R2_NON_AMPLIFICATION_ON_PARTIALITY",
    "R3_LEXICOGRAPHIC_HARD_FIRST",
    "R4_TRANSITIVE_POS_NEG_INVALIDATION",
    "R5_MODALITY_AUTHORITY_ORTHOGONALITY",
    "R6_HONEST_BUDGET_EXHAUSTION",
];

pub const ZERO_AI_INSIDE_COMPILER: bool = true;
pub const AI_ROLE_POLICY: &str = "EXTERNAL_USER_ONLY";

/// Closed set of pure control-structure keywords recognized by the L1 `.gift` surface parser.
/// Strictly zero business-domain vocabulary.
pub const L1_CONTROL_ONLY_KEYWORDS: &[&str] = &[
    "import",
    "profile",
    "as",
    "export",
    "design",
    "record",
    "enum",
    "state",
    "transition",
    "extern",
    "capability",
    "must",
    "forbid",
    "eventually",
    "permit",
    "prefer",
    "weight",
    "decide",
    "hole",
    "options",
    "because",
    "require",
    "use",
    "when",
    "effect",
    "authority",
    "linear",
    "once",
    "apply",
    "if",
    "then",
    "else",
    "match",
    "true",
    "false",
    "Ok",
    "Err",
    "Some",
    "None",
    "Int",
    "Bool",
    "Text",
    "Result",
    "Option",
    "List",
];

/// Business-domain keywords that MUST NEVER be admitted into L1 kernel syntax or primitives.
/// Any domain concept must live strictly outside L1 (as user `.gift` identifiers, external
/// `SugarProfile` templates, or audited `extern capability` traits).
pub const FORBIDDEN_BUSINESS_DOMAIN_KEYWORDS: &[&str] = &[
    // Finance / Clearing / Payments
    "payment",
    "currency",
    "forex",
    "fx",
    "swift",
    "iban",
    "clearing",
    "settlement",
    "escrow",
    "refund",
    "invoice",
    "ledger",
    "wire",
    "treasury",
    "payroll",
    "tax",
    "loan",
    "mortgage",
    // Governance / Compliance / RBAC
    "kyc",
    "aml",
    "sox",
    "rbac",
    "approval",
    "approver",
    "auditor",
    "compliance",
    "sanction",
    // Commerce / Warehouse / Supply Chain
    "warehouse",
    "inventory",
    "sku",
    "stock",
    "shipment",
    "order",
    "cart",
    "checkout",
    "supplier",
    // Healthcare / Clinical
    "patient",
    "diagnosis",
    "prescription",
    "clinical",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreClosureReport {
    pub schema: String,
    pub primitive_count: usize,
    pub primitives: Vec<String>,
    pub exclusion_axioms: Vec<String>,
    pub irreducible_rules: Vec<String>,
    pub l1_keyword_count: usize,
    pub domain_keyword_leaks: Vec<String>,
    pub zero_ai_inside_compiler: bool,
    pub ai_role: String,
    pub closure_locked: bool,
}

/// Validates that a candidate set of L1 keywords or primitive identifiers contains
/// zero business-domain keywords. Deterministic (`BTreeSet`), case-insensitive token check.
pub fn validate_l1_domain_purity(candidate_keywords: &[&str]) -> Result<(), Vec<String>> {
    let forbidden: BTreeSet<&str> = FORBIDDEN_BUSINESS_DOMAIN_KEYWORDS.iter().copied().collect();
    let mut leaks: BTreeSet<String> = BTreeSet::new();
    for raw in candidate_keywords {
        let lower = raw.to_ascii_lowercase();
        if forbidden.contains(lower.as_str()) {
            leaks.insert((*raw).to_owned());
            continue;
        }
        // Also split snake_case or hyphenated compound identifiers to catch embedded domain terms
        for part in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
            if !part.is_empty() && forbidden.contains(part) {
                leaks.insert((*raw).to_owned());
                break;
            }
        }
    }
    if leaks.is_empty() {
        Ok(())
    } else {
        Err(leaks.into_iter().collect())
    }
}

/// Verifies the compile-time and runtime invariants of the 5-Primitive Core Closure Lock.
pub fn verify_core_closure_lock() -> Result<CoreClosureReport, Vec<String>> {
    let mut errors = Vec::new();

    let distinct_primitives: BTreeSet<CoreControlPrimitive> =
        LOCKED_FIVE_PRIMITIVES.iter().copied().collect();
    if distinct_primitives.len() != 5 {
        errors.push(format!(
            "Expected exactly 5 distinct control primitives, found {}",
            distinct_primitives.len()
        ));
    }

    let primitive_ids: Vec<String> = LOCKED_FIVE_PRIMITIVES
        .iter()
        .map(|p| p.id().to_owned())
        .collect();
    let expected_ids: Vec<String> = LOCKED_PRIMITIVE_IDS.iter().map(|s| (*s).to_owned()).collect();
    if primitive_ids != expected_ids {
        errors.push("LOCKED_FIVE_PRIMITIVES IDs diverged from LOCKED_PRIMITIVE_IDS".to_owned());
    }

    if LOCKED_EXCLUSION_AXIOMS.len() != 5 {
        errors.push("Exclusion axioms must lock exactly A1-A5".to_owned());
    }
    if LOCKED_IRREDUCIBLE_RULES.len() != 6 {
        errors.push("Irreducible rules must lock exactly R1-R6".to_owned());
    }
    if !ZERO_AI_INSIDE_COMPILER || AI_ROLE_POLICY != "EXTERNAL_USER_ONLY" {
        errors.push("Zero-AI-Inside-Compiler iron law violated".to_owned());
    }

    let domain_keyword_leaks = match validate_l1_domain_purity(L1_CONTROL_ONLY_KEYWORDS) {
        Ok(()) => Vec::new(),
        Err(leaks) => {
            errors.push(format!("Business-domain keywords leaked into L1: {:?}", leaks));
            leaks
        }
    };

    if let Err(prim_leaks) = validate_l1_domain_purity(&LOCKED_PRIMITIVE_IDS) {
        errors.push(format!(
            "Business-domain keywords leaked into core primitive IDs: {:?}",
            prim_leaks
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(CoreClosureReport {
        schema: "gift.core-closure-lock/1".to_owned(),
        primitive_count: LOCKED_FIVE_PRIMITIVES.len(),
        primitives: primitive_ids,
        exclusion_axioms: LOCKED_EXCLUSION_AXIOMS.iter().map(|s| (*s).to_owned()).collect(),
        irreducible_rules: LOCKED_IRREDUCIBLE_RULES.iter().map(|s| (*s).to_owned()).collect(),
        l1_keyword_count: L1_CONTROL_ONLY_KEYWORDS.len(),
        domain_keyword_leaks,
        zero_ai_inside_compiler: ZERO_AI_INSIDE_COMPILER,
        ai_role: AI_ROLE_POLICY.to_owned(),
        closure_locked: true,
    })
}

/// Machine-checks `BOUNDARY_MANIFEST.json` against the locked Rust kernel constants.
pub fn verify_manifest_core_closure(manifest_json: &[u8]) -> Result<(), Vec<String>> {
    let manifest: serde_json::Value = serde_json::from_slice(manifest_json)
        .map_err(|e| vec![format!("Invalid BOUNDARY_MANIFEST.json: {e}")])?;
    let mut errors = Vec::new();

    let lock = &manifest["core_closure_lock"];
    if lock["locked"] != serde_json::json!(true) {
        errors.push("BOUNDARY_MANIFEST.json: core_closure_lock.locked must be true".to_owned());
    }
    if lock["primitive_count"] != serde_json::json!(5) {
        errors.push("BOUNDARY_MANIFEST.json: core_closure_lock.primitive_count must be 5".to_owned());
    }
    let manifest_prims: Vec<String> = lock["primitives"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let expected_prims: Vec<String> = LOCKED_PRIMITIVE_IDS.iter().map(|s| (*s).to_owned()).collect();
    if manifest_prims != expected_prims {
        errors.push(format!(
            "BOUNDARY_MANIFEST.json: core_closure_lock.primitives mismatch: got {:?}, expected {:?}",
            manifest_prims, expected_prims
        ));
    }
    if lock["domain_keywords_in_l1_forbidden"] != serde_json::json!(true) {
        errors.push("BOUNDARY_MANIFEST.json: core_closure_lock.domain_keywords_in_l1_forbidden must be true".to_owned());
    }

    let policy = &manifest["target_evolution_policy"];
    if policy["zero_ai_inside_compiler"] != serde_json::json!(true) {
        errors.push("BOUNDARY_MANIFEST.json: zero_ai_inside_compiler must be true".to_owned());
    }
    if policy["ai_role"] != serde_json::json!("EXTERNAL_USER_ONLY") {
        errors.push("BOUNDARY_MANIFEST.json: ai_role must be EXTERNAL_USER_ONLY".to_owned());
    }
    if policy["m1_primary_target"] != serde_json::json!("rust_only") {
        errors.push("BOUNDARY_MANIFEST.json: m1_primary_target must be rust_only".to_owned());
    }
    if policy["m0_js_policy"] != serde_json::json!("FROZEN_COMPAT_ONLY") {
        errors.push("BOUNDARY_MANIFEST.json: m0_js_policy must be FROZEN_COMPAT_ONLY".to_owned());
    }
    if policy["m1_js_expansion"] != serde_json::json!("FORBIDDEN") {
        errors.push("BOUNDARY_MANIFEST.json: m1_js_expansion must be FORBIDDEN".to_owned());
    }
    if policy["diff_gift_cli_protocol"]
        != serde_json::json!("gift-author-kernel --diff-gift <old.gift> <new.gift>")
    {
        errors.push(
            "BOUNDARY_MANIFEST.json: diff_gift_cli_protocol missing or mismatched".to_owned(),
        );
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_closure_lock_is_valid_and_domain_pure() {
        let report = verify_core_closure_lock().expect("5-primitive core closure lock must pass");
        assert!(report.closure_locked);
        assert_eq!(report.primitive_count, 5);
        assert_eq!(report.exclusion_axioms.len(), 5);
        assert_eq!(report.irreducible_rules.len(), 6);
        assert!(report.domain_keyword_leaks.is_empty());
        assert!(report.zero_ai_inside_compiler);
        assert_eq!(report.ai_role, "EXTERNAL_USER_ONLY");
    }

    #[test]
    fn domain_purity_validator_catches_business_keyword_leaks() {
        let leaked = validate_l1_domain_purity(&[
            "must",
            "forbid",
            "transition",
            "swift",
            "escrow_balance",
            "inventory",
            "kyc",
        ])
        .unwrap_err();
        assert!(leaked.contains(&"swift".to_owned()));
        assert!(leaked.contains(&"escrow_balance".to_owned()));
        assert!(leaked.contains(&"inventory".to_owned()));
        assert!(leaked.contains(&"kyc".to_owned()));
        assert!(!leaked.contains(&"must".to_owned()));
    }
}
