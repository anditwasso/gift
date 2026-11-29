//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Live Wall 2 `GFC1 v2` conservation & non-negativity certification for designs and specs,
//! plus Stage 5 <-> Wall 2 cross-boundary contract validation (22-opcode `GFC1 v2`,
//! Domain 18 `GFTSPAN2` / `GFC1:V2:CERT` SHA-256 domain alignment, and target-derived
//! `Stage5TargetStackPolicy` threading into `rust0_ast_verifier`).

const WIRE_MAGIC_GFTSPAN2: &str = "GFTSPAN2";
use super::linear_eval::eval_bool_expr_on_state;
use super::must_bounds::{effective_guard_lb_at, extract_non_negative_vars_from_must};
use super::transition_lowering::{
    build_conserved_groups, initial_state_map, lower_transition, select_representative_param_value,
};
use super::{DesignVerificationCert, VerifiedProgram, VerifyDiagnostic};
use crate::diagnostic_catalog_ssot::ERR_E_VER_WALL2_REJECTED;
use crate::stack_bound::{
    DEFAULT_EMBEDDED_THREAD_STACK_BYTES, ERR_MEM_STACK_BUDGET_LAW, StackBudget,
};
use crate::vcgen_wall2_certifier::{
    ConservationObligation, TransitionSpec, VcOutcome, certify_conservation_with_wall2,
};
use crate::{
    DesignDecl, DesignSpecItem, Expr, Program, SpecConservesDecl, synthesize_conservation_proof,
};
use gift_kernel_checker::wire_codecs::{
    DOMAIN_TAG_GFTSPAN2, GFTSPAN2_MAGIC, GFTSPAN2_VERSION, Gfc1Opcode,
};
use gift_kernel_checker::{GFC1_V2_MAGIC, verify_gfc1_proof};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const ERR_E_VER_ARITH_OVERFLOW: &str = "E-VER-ARITH-OVERFLOW";
const ERR_E_VER_CONSERVATION_VIOLATED: &str = "E-VER-CONSERVATION-VIOLATED";
const ERR_E_VER_INIT_INVARIANT_VIOLATED: &str = "E-VER-INIT-INVARIANT-VIOLATED";
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";
const ERR_E_VER_UNKNOWN_STATE: &str = "E-VER-UNKNOWN-STATE";

/// Canonical Wall 2 `GFC1 v2` certificate trailer SHA-256 domain separation tag,
/// aligned byte-for-byte with `gift-verifier/src/gfc1_cert.rs::DOMAIN_CERT_V2`.
pub const WALL2_DOMAIN_CERT_V2: &[u8] = b"GIFT:GFC1:V2:CERT\0";

/// Canonical Domain 18 `GFTSPAN2` SHA-256 domain separation tag, aligned with
/// `gift-kernel-checker/src/wire_codecs/limits.rs::DOMAIN_TAG_GFTSPAN2` and
/// `gift-codec/src/wire_types.rs::DOMAIN_TAG_18`.
pub const WALL2_DOMAIN_GFTSPAN2_FILE: &[u8] = DOMAIN_TAG_GFTSPAN2;

/// Complete canonical 22-opcode `GFC1 v2` table in ascending byte order, matching
/// `gift-verifier::gfc1_cert::Gfc1Opcode::ALL_22` and
/// `gift-kernel-checker::wire_codecs::Gfc1Opcode`.
///
/// `0x00` and all undefined opcode bytes are unconditionally rejected fail-closed.
pub const WALL2_GFC1_V2_OPCODES: [u8; 22] = [
    0x01, // Input
    0x02, // Rup
    0x03, // Congruence
    0x04, // Transitivity
    0x05, // Symmetry
    0x06, // Farkas
    0x07, // OptExhaust
    0x08, // CollBounds
    0x09, // ArithChecked
    0x0A, // PolyCone
    0x0B, // IntervalCert
    0x10, // MapEmpty
    0x11, // MapRoW
    0x12, // MapDel
    0x13, // MapDelta
    0x14, // SetAx
    0x15, // VecPushPop
    0x16, // VecSet
    0x17, // SliceBound
    0x18, // DetOrder
    0x19, // SlabUndoInv
    0xFF, // DevHole (unconditionally rejected in strict mode)
];

/// Stage 5 target-derived stack policy threaded into Wall 2 `rust0_ast_verifier::TargetStackPolicy`,
/// enforcing the Class 1 relational law:
/// `1 <= effective_max_step_stack_bytes <= target_thread_stack_bytes / 4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stage5TargetStackPolicy {
    pub target_thread_stack_bytes: usize,
    pub configured_max_step_stack_bytes: Option<usize>,
}

impl Stage5TargetStackPolicy {
    /// Default policy for embedded `core_m0` targets (`64 KiB` thread stack -> `16 KiB` step cap).
    #[inline]
    pub const fn embedded_core_m0() -> Self {
        Self {
            target_thread_stack_bytes: DEFAULT_EMBEDDED_THREAD_STACK_BYTES,
            configured_max_step_stack_bytes: None,
        }
    }

    /// Constructs a target-derived stack policy from the target thread stack size and an
    /// optional explicit step stack cap.
    #[inline]
    pub const fn new(
        target_thread_stack_bytes: usize,
        configured_max_step_stack_bytes: Option<usize>,
    ) -> Self {
        Self {
            target_thread_stack_bytes,
            configured_max_step_stack_bytes,
        }
    }

    /// Returns a copy of this policy with an explicit configured step stack budget.
    #[inline]
    pub const fn with_max_step_stack_bytes(mut self, max_step_stack_bytes: usize) -> Self {
        self.configured_max_step_stack_bytes = Some(max_step_stack_bytes);
        self
    }

    /// Converts a Stage 4/5 [`StackBudget`] into a [`Stage5TargetStackPolicy`] without
    /// silently falling back to hardcoded embedded constants.
    #[inline]
    pub const fn from_stack_budget(budget: StackBudget) -> Self {
        Self {
            target_thread_stack_bytes: budget.thread_stack_bytes,
            configured_max_step_stack_bytes: Some(budget.max_step_stack_bytes),
        }
    }

    /// Resolves and validates the effective step stack budget under the Class 1 law:
    /// `target_thread_stack_bytes >= 4` and `1 <= max_step_stack_bytes <= target_thread_stack_bytes / 4`.
    pub fn effective_max_stack_bytes(&self) -> Result<usize, VerifyDiagnostic> {
        let quarter = self.target_thread_stack_bytes / 4;
        if self.target_thread_stack_bytes == 0 || quarter == 0 {
            return Err(VerifyDiagnostic {
                code: ERR_MEM_STACK_BUDGET_LAW.to_string(),
                design_name: "<target_stack_policy>".to_string(),
                transition: "<policy>".to_string(),
                reason: format!(
                    "E-LIMIT-STACK-LAW: target_thread_stack_bytes ({}) must be >= 4",
                    self.target_thread_stack_bytes
                ),
                counterexample: BTreeMap::new(),
                fix_hint:
                    "configure target_thread_stack_bytes >= 4 (e.g. 65536 for embedded core_m0)"
                        .to_string(),
            });
        }
        match self.configured_max_step_stack_bytes {
            Some(0) => Err(VerifyDiagnostic {
                code: ERR_MEM_STACK_BUDGET_LAW.to_string(),
                design_name: "<target_stack_policy>".to_string(),
                transition: "<policy>".to_string(),
                reason: "E-LIMIT-STACK-LAW: max_step_stack_bytes must be > 0".to_string(),
                counterexample: BTreeMap::new(),
                fix_hint: format!("set max_step_stack_bytes within 1..={quarter}"),
            }),
            Some(cfg) if cfg > quarter => Err(VerifyDiagnostic {
                code: ERR_MEM_STACK_BUDGET_LAW.to_string(),
                design_name: "<target_stack_policy>".to_string(),
                transition: "<policy>".to_string(),
                reason: format!(
                    "E-LIMIT-STACK-LAW: max_step_stack_bytes ({cfg}) exceeds target.thread_stack_bytes / 4 ({quarter})"
                ),
                counterexample: BTreeMap::new(),
                fix_hint: format!(
                    "reduce max_step_stack_bytes to <= {quarter} or increase target_thread_stack_bytes"
                ),
            }),
            Some(cfg) => Ok(cfg),
            None => Ok(quarter),
        }
    }

    /// Converts this validated policy into a Class 1 [`StackBudget`] for Stage 4/5 call-graph checks.
    pub fn to_stack_budget(&self) -> Result<StackBudget, VerifyDiagnostic> {
        let effective = self.effective_max_stack_bytes()?;
        StackBudget::new(self.target_thread_stack_bytes, effective).map_err(|diag| {
            VerifyDiagnostic {
                code: diag.code.to_string(),
                design_name: "<target_stack_policy>".to_string(),
                transition: "<policy>".to_string(),
                reason: diag.message,
                counterexample: BTreeMap::new(),
                fix_hint: format!(
                    "ensure 1 <= max_step_stack_bytes <= {}",
                    self.target_thread_stack_bytes / 4
                ),
            }
        })
    }

    /// Formats deterministic CLI flags for threading this validated policy directly into
    /// `gift-verifier` (`--thread-stack-bytes <N> --max-stack-bytes <M>`).
    pub fn to_verifier_cli_args(&self) -> Result<Vec<String>, VerifyDiagnostic> {
        let effective = self.effective_max_stack_bytes()?;
        Ok(vec![
            "--thread-stack-bytes".to_string(),
            self.target_thread_stack_bytes.to_string(),
            "--max-stack-bytes".to_string(),
            effective.to_string(),
        ])
    }
}

impl Default for Stage5TargetStackPolicy {
    #[inline]
    fn default() -> Self {
        Self::embedded_core_m0()
    }
}

/// Aggregated Stage 5 verification outcome paired with the validated Wall 2 handoff contract
/// (`Stage5TargetStackPolicy`, 22-opcode `GFC1 v2`, and SHA-256 domain separation tags).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedProgramWithPolicy {
    pub verified: VerifiedProgram,
    pub stack_policy: Stage5TargetStackPolicy,
    pub effective_max_stack_bytes: usize,
    pub gfc1_opcode_count: usize,
    pub gfc1_cert_domain_tag: &'static [u8],
    pub gftspan2_domain_tag: &'static [u8],
}

/// Computes the exact domain-separated SHA-256 digest using the same length-prefixed framing
/// as `gift-verifier/src/gfc1_cert.rs::domain_sha256`:
/// `SHA-256(u16_le(|domain|) || domain || u64_le(|payload|) || payload)`.
#[inline]
pub fn compute_wall2_domain_sha256(domain: &[u8], payload: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update((domain.len() as u16).to_le_bytes());
    hasher.update(domain);
    hasher.update((payload.len() as u64).to_le_bytes());
    hasher.update(payload);
    hasher.finalize().into()
}

/// Validates that a `GFC1 v2` opcode stream strictly conforms to the canonical 22-opcode
/// contract (`0x00` and all undefined bytes rejected fail-closed; `0xFF` `DevHole` rejected
/// in strict mode; hollow empty streams rejected fail-closed).
pub fn validate_gfc1_v2_opcode_stream(
    opcodes: &[u8],
    strict: bool,
) -> Result<usize, VerifyDiagnostic> {
    if opcodes.is_empty() {
        return Err(VerifyDiagnostic {
            code: ERR_E_VER_WALL2_REJECTED.to_string(),
            design_name: "<gfc1_v2>".to_string(),
            transition: "<opcode_stream>".to_string(),
            reason: "hollow GFC1 v2 opcode stream rejected fail-closed (0 steps)".to_string(),
            counterexample: BTreeMap::new(),
            fix_hint: "emit at least one canonical GFC1 v2 proof step".to_string(),
        });
    }

    for (idx, &raw) in opcodes.iter().enumerate() {
        let opcode = Gfc1Opcode::from_u8(raw).map_err(|_| VerifyDiagnostic {
            code: ERR_E_VER_WALL2_REJECTED.to_string(),
            design_name: "<gfc1_v2>".to_string(),
            transition: format!("step[{idx}]"),
            reason: format!(
                "invalid GFC1 v2 opcode byte 0x{raw:02X} rejected fail-closed (0x00 and undefined opcodes forbidden)"
            ),
            counterexample: BTreeMap::new(),
            fix_hint: "emit only canonical 22-opcode GFC1 v2 opcodes (0x01..=0x0B, 0x10..=0x19)"
                .to_string(),
        })?;

        if strict && opcode == Gfc1Opcode::DevHole {
            return Err(VerifyDiagnostic {
                code: ERR_E_VER_WALL2_REJECTED.to_string(),
                design_name: "<gfc1_v2>".to_string(),
                transition: format!("step[{idx}]"),
                reason: "GFC1 v2 DevHole opcode (0xFF) is unconditionally rejected in strict mode"
                    .to_string(),
                counterexample: BTreeMap::new(),
                fix_hint:
                    "replace DevHole (0xFF) with a complete kernel-checkable proof derivation"
                        .to_string(),
            });
        }
    }

    Ok(opcodes.len())
}

/// Verifies cross-boundary alignment between Stage 5 and Wall 2 cryptographic domain
/// separation tags (`GIFT:GFC1:V2:CERT\0` and Domain 18 `GIFT:GFTSPAN2:FILE:V1\0`).
pub fn verify_wall2_domain_tags_aligned() -> Result<(), VerifyDiagnostic> {
    let cert_ok =
        WALL2_DOMAIN_CERT_V2 == b"GIFT:GFC1:V2:CERT\0" && WALL2_DOMAIN_CERT_V2.ends_with(b"\0");
    let span2_ok = WALL2_DOMAIN_GFTSPAN2_FILE == b"GIFT:GFTSPAN2:FILE:V1\0"
        && WALL2_DOMAIN_GFTSPAN2_FILE.ends_with(b"\0")
        && GFTSPAN2_MAGIC == WIRE_MAGIC_GFTSPAN2.as_bytes()
        && GFTSPAN2_VERSION == 2;
    let distinct_ok = WALL2_DOMAIN_CERT_V2 != WALL2_DOMAIN_GFTSPAN2_FILE;

    if !cert_ok || !span2_ok || !distinct_ok {
        return Err(VerifyDiagnostic {
            code: ERR_E_VER_WALL2_REJECTED.to_string(),
            design_name: "<wall2_domain_tags>".to_string(),
            transition: "<domain_alignment>".to_string(),
            reason: "Stage 5 <-> Wall 2 SHA-256 domain separation tag drift detected".to_string(),
            counterexample: BTreeMap::new(),
            fix_hint: "align WALL2_DOMAIN_CERT_V2 and DOMAIN_TAG_GFTSPAN2 across frontend, kernel-checker, and gift-verifier"
                .to_string(),
        });
    }

    Ok(())
}

/// Validates that a Wall 2 `gfc1v2:<32-hex>` receipt digest is well-formed and non-empty.
fn is_valid_gfc1_receipt_digest(digest: &str) -> bool {
    let Some(hex) = digest.strip_prefix("gfc1v2:") else {
        return false;
    };
    hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Verifies a single top-level `spec conserves` declaration live against the Wall 2
/// `GFC1 v2` kernel (`crate::synthesize_conservation_proof` + `verify_gfc1_proof`).
fn verify_top_level_spec_wall2(spec: &SpecConservesDecl) -> Result<(), VerifyDiagnostic> {
    let dag = synthesize_conservation_proof(spec);
    match verify_gfc1_proof(&dag) {
        Ok(receipt) => {
            if receipt.magic != GFC1_V2_MAGIC
                || receipt.step_count == 0
                || receipt.rule_counts.contains_key("TrustHole")
            {
                return Err(VerifyDiagnostic {
                    code: ERR_E_VER_WALL2_REJECTED.to_string(),
                    design_name: format!("spec::{}", spec.name),
                    transition: "<spec_conserves>".to_string(),
                    reason: format!(
                        "Wall 2 GFC1 v2 receipt for `spec conserves {}` failed strict non-hollow/zero-hole validation (magic=`{}`, steps={})",
                        spec.name, receipt.magic, receipt.step_count
                    ),
                    counterexample: BTreeMap::new(),
                    fix_hint: format!(
                        "ensure `spec conserves {}` produces a non-empty strict GFC1 v2 proof without TrustHole steps",
                        spec.name
                    ),
                });
            }
            Ok(())
        }
        Err(err) => Err(VerifyDiagnostic {
            code: ERR_E_VER_WALL2_REJECTED.to_string(),
            design_name: format!("spec::{}", spec.name),
            transition: "<spec_conserves>".to_string(),
            reason: format!(
                "Wall 2 GFC1 v2 kernel rejected top-level `spec conserves {}`: {err}",
                spec.name
            ),
            counterexample: BTreeMap::new(),
            fix_hint: format!(
                "check parameter declarations and conservation axioms for `spec conserves {}`",
                spec.name
            ),
        }),
    }
}

/// Verifies a single `DesignDecl` state machine live against Wall 2 via
/// `vcgen_wall2_certifier::certify_conservation_with_wall2`.
fn verify_design_wall2(design: &DesignDecl) -> Result<DesignVerificationCert, VerifyDiagnostic> {
    let declared_states: BTreeSet<String> = design.states.iter().map(|s| s.name.clone()).collect();
    let init_state = initial_state_map(design);

    let mut conserved_vars: Vec<String> = Vec::new();
    let mut conserved_seen: BTreeSet<String> = BTreeSet::new();
    let mut single_conserves: Vec<String> = Vec::new();
    let mut pair_conserves: Vec<(String, String)> = Vec::new();
    let mut non_negative_vars: Vec<String> = Vec::new();
    let mut non_negative_seen: BTreeSet<String> = BTreeSet::new();
    let mut must_exprs: Vec<&Expr> = Vec::new();

    for item in &design.specs {
        match item {
            DesignSpecItem::ConservesSingle(v) => {
                if !declared_states.contains(v) {
                    return Err(VerifyDiagnostic {
                        code: ERR_E_VER_UNKNOWN_STATE.to_string(),
                        design_name: design.name.clone(),
                        transition: "<spec>".to_string(),
                        reason: format!(
                            "design `{}` conserves undeclared state variable `{v}`",
                            design.name
                        ),
                        counterexample: init_state,
                        fix_hint: format!(
                            "declare `state {v}: Int = 0;` inside `design {}`",
                            design.name
                        ),
                    });
                }
                single_conserves.push(v.clone());
                if conserved_seen.insert(v.clone()) {
                    conserved_vars.push(v.clone());
                }
            }
            DesignSpecItem::ConservesPair(a, b) => {
                for v in [a, b] {
                    if !declared_states.contains(v) {
                        return Err(VerifyDiagnostic {
                            code: ERR_E_VER_UNKNOWN_STATE.to_string(),
                            design_name: design.name.clone(),
                            transition: "<spec>".to_string(),
                            reason: format!(
                                "design `{}` conserves undeclared state variable `{v}`",
                                design.name
                            ),
                            counterexample: init_state,
                            fix_hint: format!(
                                "declare `state {v}: Int = 0;` inside `design {}`",
                                design.name
                            ),
                        });
                    }
                    if conserved_seen.insert(v.clone()) {
                        conserved_vars.push(v.clone());
                    }
                }
                pair_conserves.push((a.clone(), b.clone()));
            }
            DesignSpecItem::Must(inv_expr) => {
                extract_non_negative_vars_from_must(
                    &design.name,
                    inv_expr,
                    &declared_states,
                    &init_state,
                    &mut non_negative_vars,
                    &mut non_negative_seen,
                )?;
                must_exprs.push(inv_expr);
            }
        }
    }

    let conserved_groups = build_conserved_groups(&single_conserves, &pair_conserves);

    // Any conserved state initialized to `>= 0` is also enforced non-negative by default
    // so underflowing debits without sufficient guards are always caught.
    for v in &conserved_vars {
        if init_state.get(v).copied().unwrap_or(0) >= 0 && non_negative_seen.insert(v.clone()) {
            non_negative_vars.push(v.clone());
        }
    }

    // Verify initial state satisfies all non-negativity invariants.
    for v in &non_negative_vars {
        let init_val = init_state.get(v).copied().unwrap_or(0);
        if init_val < 0 {
            return Err(VerifyDiagnostic {
                code: ERR_E_VER_INIT_INVARIANT_VIOLATED.to_string(),
                design_name: design.name.clone(),
                transition: "<init>".to_string(),
                reason: format!(
                    "initial state for `{v}` is {init_val}, violating non-negativity invariant `{v} >= 0`"
                ),
                counterexample: init_state,
                fix_hint: format!("initialize `state {v}: Int` to a non-negative value (>= 0)"),
            });
        }
    }

    // Verify initial state satisfies all concrete `spec must` / `spec forbid` boolean invariants.
    for inv_expr in &must_exprs {
        if eval_bool_expr_on_state(inv_expr, &init_state) == Some(false) {
            return Err(VerifyDiagnostic {
                code: ERR_E_VER_INIT_INVARIANT_VIOLATED.to_string(),
                design_name: design.name.clone(),
                transition: "<init>".to_string(),
                reason: format!(
                    "initial state of `design {}` violates `spec must`/`spec forbid` invariant",
                    design.name
                ),
                counterexample: init_state,
                fix_hint: format!(
                    "adjust initial `state` values in `design {}` so all `spec must` and `spec forbid` invariants hold initially",
                    design.name
                ),
            });
        }
    }

    let mut lowered_transitions = Vec::with_capacity(design.transitions.len());
    for tr in &design.transitions {
        lowered_transitions.push(lower_transition(
            &design.name,
            tr,
            &declared_states,
            &init_state,
        )?);
    }

    // Instantiate each lowered transition at a sound representative parameter value
    // and track parameter bindings for counterexample enrichment.
    let mut transition_specs = Vec::with_capacity(lowered_transitions.len());
    let mut transition_param_witness: BTreeMap<String, (String, i128)> = BTreeMap::new();

    for ltr in &lowered_transitions {
        let param_val =
            select_representative_param_value(ltr, &conserved_groups, &non_negative_vars);
        if !ltr.param_name.is_empty() {
            transition_param_witness.insert(ltr.name.clone(), (ltr.param_name.clone(), param_val));
        }

        let mut concrete_guard_lbs = BTreeMap::new();
        for (var, lbs) in &ltr.guard_lbs {
            let Some(bound) = effective_guard_lb_at(lbs, param_val) else {
                return Err(VerifyDiagnostic {
                    code: ERR_E_VER_ARITH_OVERFLOW.to_string(),
                    design_name: design.name.clone(),
                    transition: ltr.name.clone(),
                    reason: format!(
                        "checked i128 overflow evaluating guard lower bound for `{var}`"
                    ),
                    counterexample: init_state,
                    fix_hint: "use smaller guard constants that fit cleanly within i128"
                        .to_string(),
                });
            };
            concrete_guard_lbs.insert(var.clone(), bound);
        }

        let mut concrete_deltas = BTreeMap::new();
        for (var, &delta) in &ltr.deltas {
            let Some(val) = delta.eval(param_val) else {
                return Err(VerifyDiagnostic {
                    code: ERR_E_VER_ARITH_OVERFLOW.to_string(),
                    design_name: design.name.clone(),
                    transition: ltr.name.clone(),
                    reason: format!("checked i128 overflow evaluating delta for `{var}`"),
                    counterexample: init_state,
                    fix_hint: "use smaller delta constants that fit cleanly within i128"
                        .to_string(),
                });
            };
            concrete_deltas.insert(var.clone(), val);
        }

        transition_specs.push(TransitionSpec {
            name: ltr.name.clone(),
            guard_lower_bounds: concrete_guard_lbs,
            deltas: concrete_deltas,
        });
    }

    // If a design declares multiple disjoint conservation pools (e.g. two independent
    // `spec conserves` pairs), verify each pool independently so cross-pool leakage
    // cannot cancel out across pools.
    if conserved_groups.len() > 1 {
        for tr in &transition_specs {
            for group in &conserved_groups {
                let mut group_delta: i128 = 0;
                for var in group {
                    let d = tr.deltas.get(var).copied().unwrap_or(0);
                    let Some(next) = group_delta.checked_add(d) else {
                        return Err(VerifyDiagnostic {
                            code: ERR_E_VER_ARITH_OVERFLOW.to_string(),
                            design_name: design.name.clone(),
                            transition: tr.name.clone(),
                            reason: format!(
                                "checked i128 overflow summing conservation pool [{}]",
                                group.join(" + ")
                            ),
                            counterexample: init_state,
                            fix_hint: "use smaller transition deltas within i128".to_string(),
                        });
                    };
                    group_delta = next;
                }
                if group_delta != 0 {
                    let mut witness = BTreeMap::new();
                    for v in &declared_states {
                        let lb = tr.guard_lower_bounds.get(v).copied().unwrap_or(0).max(0);
                        witness.insert(v.clone(), lb);
                    }
                    if let Some((param_name, param_val)) = transition_param_witness.get(&tr.name) {
                        witness.entry(param_name.clone()).or_insert(*param_val);
                    }
                    return Err(VerifyDiagnostic {
                        code: ERR_E_VER_CONSERVATION_VIOLATED.to_string(),
                        design_name: design.name.clone(),
                        transition: tr.name.clone(),
                        reason: format!(
                            "conservation violated for pool [{}]: WP delta sum is {group_delta} (expected 0)",
                            group.join(" + ")
                        ),
                        counterexample: witness,
                        fix_hint: format!(
                            "ensure the sum of state deltas across [{}] in `on {}` equals 0",
                            group.join(" + "),
                            tr.name
                        ),
                    });
                }
            }
        }
    }

    let obligation = ConservationObligation {
        conserved_vars,
        non_negative_vars,
        transitions: transition_specs,
    };

    match certify_conservation_with_wall2(&obligation) {
        VcOutcome::Verified {
            proof_steps,
            wall2_verified,
            receipt_digest,
        } => {
            if !wall2_verified || proof_steps == 0 || !is_valid_gfc1_receipt_digest(&receipt_digest)
            {
                return Err(VerifyDiagnostic {
                    code: ERR_E_VER_WALL2_REJECTED.to_string(),
                    design_name: design.name.clone(),
                    transition: "<wall2_cert>".to_string(),
                    reason: format!(
                        "Wall 2 GFC1 v2 certification returned invalid or hollow receipt (verified={wall2_verified}, steps={proof_steps}, digest=`{receipt_digest}`)"
                    ),
                    counterexample: init_state,
                    fix_hint: format!(
                        "ensure `design {}` passes live Wall 2 GFC1 v2 certification with a non-empty receipt",
                        design.name
                    ),
                });
            }
            Ok(DesignVerificationCert {
                design_name: design.name.clone(),
                proof_steps,
                wall2_verified,
                receipt_digest,
            })
        }
        VcOutcome::Counterexample {
            transition,
            reason,
            mut witness_state,
        } => {
            // Attach the witness parameter value if the failing transition had a parameter.
            if let Some((param_name, param_val)) = transition_param_witness.get(&transition) {
                witness_state
                    .entry(param_name.clone())
                    .or_insert(*param_val);
            }

            let (code, fix_hint) = if reason.contains("conservation violated") {
                (
                    ERR_E_VER_CONSERVATION_VIOLATED.to_string(),
                    format!(
                        "ensure the sum of state deltas across conserved variables in `on {transition}` equals 0"
                    ),
                )
            } else if reason.contains("non-negativity violated") {
                (
                    ERR_E_VER_NONNEG_VIOLATED.to_string(),
                    format!(
                        "strengthen the `when` guard on `on {transition}` so every debited state variable is at least its debit amount"
                    ),
                )
            } else {
                (
                    ERR_E_VER_WALL2_REJECTED.to_string(),
                    format!(
                        "inspect `on {transition}` in `design {}` to satisfy Wall 2 conservation and bounds obligations",
                        design.name
                    ),
                )
            };

            Err(VerifyDiagnostic {
                code,
                design_name: design.name.clone(),
                transition,
                reason,
                counterexample: witness_state,
                fix_hint,
            })
        }
    }
}

/// Stage 4->5 single-spine verification entry point.
///
/// Lowers every `design` state machine's `conserves`/`must` specs and `on` transitions
/// into `ConservationObligation` and runs live Wall 2 certification via
/// `vcgen_wall2_certifier::certify_conservation_with_wall2`, plus verifies every top-level
/// `spec conserves` law live against Wall 2 (`synthesize_conservation_proof` +
/// `gift_kernel_checker::verify_gfc1_proof`).
///
/// Any conservation, non-negativity, unknown-state, non-linear update, or Wall 2
/// kernel failure returns `Err(diagnostics)` with concrete `counterexample` witness states.
pub fn verify_program_spine(program: &Program) -> Result<VerifiedProgram, Vec<VerifyDiagnostic>> {
    let mut diagnostics: Vec<VerifyDiagnostic> = Vec::new();
    let mut design_certs: Vec<DesignVerificationCert> = Vec::with_capacity(program.designs.len());
    let mut spec_receipt_count: usize = 0;

    // 1. Verify all top-level `spec conserves` declarations live against Wall 2.
    for spec in &program.specs {
        match verify_top_level_spec_wall2(spec) {
            Ok(()) => {
                spec_receipt_count += 1;
            }
            Err(diag) => diagnostics.push(diag),
        }
    }

    // 2. Verify all `design` state machines live against Wall 2 VCGen + GFC1 v2 kernel.
    for design in &program.designs {
        match verify_design_wall2(design) {
            Ok(cert) => design_certs.push(cert),
            Err(diag) => diagnostics.push(diag),
        }
    }

    // 3. Verify all type-owned `always`/`keep`/`never` invariants on `program.records`.
    let type_invariant_certs = match super::type_invariants::verify_record_invariants_from_program(program) {
        Ok(certs) => certs,
        Err(errs) => {
            diagnostics.extend(errs);
            Vec::new()
        }
    };

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let all_wall2_verified = design_certs.iter().all(|c| c.wall2_verified)
        && type_invariant_certs.iter().all(|c| c.wall2_verified);
    if !all_wall2_verified {
        return Err(vec![VerifyDiagnostic {
            code: ERR_E_VER_WALL2_REJECTED.to_string(),
            design_name: "<program>".to_string(),
            transition: "<wall2_cert>".to_string(),
            reason: "one or more designs or type invariants did not achieve Wall 2 verification".to_string(),
            counterexample: BTreeMap::new(),
            fix_hint: "ensure all design state machines and type-owned invariants pass live Wall 2 GFC1 v2 certification"
                .to_string(),
        }]);
    }
    Ok(VerifiedProgram {
        design_certs,
        type_invariant_certs,
        spec_receipt_count,
        all_wall2_verified,
    })
}

/// Stage 4->5 single-spine verification entry point parameterized by a target-derived
/// [`Stage5TargetStackPolicy`] (no hardcoded 16 KiB fallback).
///
/// Enforces fail-closed Class 1 stack-law validation (`<= target.thread_stack_bytes / 4`),
/// verifies Stage 5 <-> Wall 2 SHA-256 domain separation tag alignment (`GIFT:GFC1:V2:CERT\0`
/// and Domain 18 `GIFT:GFTSPAN2:FILE:V1\0`), and executes live Wall 2 verification.
pub fn verify_program_spine_with_stack_policy(
    program: &Program,
    stack_policy: Stage5TargetStackPolicy,
) -> Result<VerifiedProgramWithPolicy, Vec<VerifyDiagnostic>> {
    let mut preflight_errors: Vec<VerifyDiagnostic> = Vec::new();
    let effective_max_stack_bytes = match stack_policy.effective_max_stack_bytes() {
        Ok(limit) => limit,
        Err(diag) => {
            preflight_errors.push(diag);
            0
        }
    };
    if let Err(diag) = verify_wall2_domain_tags_aligned() {
        preflight_errors.push(diag);
    }
    if !preflight_errors.is_empty() {
        return Err(preflight_errors);
    }

    let verified = verify_program_spine(program)?;
    Ok(VerifiedProgramWithPolicy {
        verified,
        stack_policy,
        effective_max_stack_bytes,
        gfc1_opcode_count: WALL2_GFC1_V2_OPCODES.len(),
        gfc1_cert_domain_tag: WALL2_DOMAIN_CERT_V2,
        gftspan2_domain_tag: WALL2_DOMAIN_GFTSPAN2_FILE,
    })
}
