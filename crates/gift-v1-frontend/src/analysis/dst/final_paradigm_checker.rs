// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)
// @spec(SPEC-M3)
// @spec(SPEC-M4)
// @spec(SPEC-M8)

//! Final Unified Frontend Paradigm Checkers (`ADR-063` / `ADR-064` / `G-07`–`G-17`).
//!
//! Enforces all 10 second- and third-order frontend soundness invariants:
//!
//!   Single-`_` placeholder cardinality (`E-SYN-MULTI-PLACEHOLDER`)
//!
//!   `check cond else { e }` `Never`-type dominance (`E-TYP-GUARD-MUST-BE-NEVER`)
//!
//!   Statement-level `when` without `else` unit/`Never` rule (`E-TYP-WHEN-MISSING-ELSE`)
//!
//!   Intra-transition invariant atomicity & no-reentrancy (`E-VER-INVARIANT-BROKEN-AT-CALL`)
//!
//!   Scoped `port`/`bind` closure non-escape (`E-EFF-CLOSURE-ESCAPE`)
//!
//!   Cross-suspension `StaleView<E>` decay (`E-TYP-STALE-AFTER-SUSPEND`)
//!
//!   String interpolation `Secret<T>` TINI block (`E-SEC-SECRET-IN-INTERP`) & `Untrusted<T>` taint lift
//!
//!   Separation-logic footprint slicer for incremental `Entity` law re-verification
//!
//!   Evidence-lattice meet anti-laundering for `decide` holes (`E-VER-PROOF-LAUNDERING`)
//!
//!   Zone A `schema.lock` `--strict` layout widening hard gate (`E-OWN-LAYOUT-WIDENED`)

use crate::diagnostic_catalog_ssot::{
    ERR_E_EFF_CLOSURE_ESCAPE,
    ERR_E_OWN_LAYOUT_WIDENED,
    ERR_E_SEC_SECRET_IN_INTERP,
    ERR_E_SYN_MULTI_PLACEHOLDER,
    ERR_E_TYP_GUARD_MUST_BE_NEVER,
    ERR_E_TYP_STALE_AFTER_SUSPEND,
    ERR_E_TYP_WHEN_MISSING_ELSE,
    ERR_E_VER_INDEX_UNPROVED,
    ERR_E_VER_INVARIANT_BROKEN_AT_CALL,
    ERR_E_VER_PROOF_LAUNDERING,
};

const ERR_E_OWN_MUTATING_METHOD_FORBIDDEN: &str = "E-OWN-MUTATING-METHOD-FORBIDDEN";

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParadigmDiag {
    pub code: String,
    pub message: String,
    pub witness: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ControlType {
    Never,
    Unit,
    Value,
}

///
///   Single-`_` placeholder rule: at most 1 standalone `_` per call argument.
pub fn check_single_placeholder_arg(arg_placeholder_count: usize) -> Result<(), ParadigmDiag> {
    if arg_placeholder_count <= 1 {
        Ok(())
    } else {
        Err(ParadigmDiag {
            code: ERR_E_SYN_MULTI_PLACEHOLDER.to_string(),
            message: format!(
                "call argument contains {arg_placeholder_count} `_` placeholders; at most 1 is permitted"
            ),
            witness: "use explicit lambda `x => ...` or `(a, b) => ...`".to_string(),
        })
    }
}

///
///   `check cond else { e }` requires `e : Never` (`Err(...)?` or `break`).
pub fn check_flat_guard_else_type(else_ty: ControlType) -> Result<(), ParadigmDiag> {
    if else_ty == ControlType::Never {
        Ok(())
    } else {
        Err(ParadigmDiag {
            code: ERR_E_TYP_GUARD_MUST_BE_NEVER.to_string(),
            message: format!(
                "`check ... else` block has type `{else_ty:?}`, expected diverging `Never`"
            ),
            witness: "terminate the `else` block with `Err(...)?` or `break`".to_string(),
        })
    }
}

///
///   Statement-level `when cond { ... }` without `else` requires `Unit` or `Never`.
pub fn check_when_without_else(body_ty: ControlType) -> Result<(), ParadigmDiag> {
    match body_ty {
        ControlType::Unit | ControlType::Never => Ok(()),
        ControlType::Value => Err(ParadigmDiag {
            code: ERR_E_TYP_WHEN_MISSING_ELSE.to_string(),
            message: "`when` expression producing a value must include an `else` branch"
                .to_string(),
            witness: "add `else { ... }` matching the branch type".to_string(),
        }),
    }
}

///
///   Intra-transition invariant atomicity: forbids observable `port` or re-entrant calls
///    while entity fields are mid-mutation before invariant closure.
pub fn check_intra_transition_atomicity(
    mutated_fields_open: bool,
    invokes_observable_port_or_reentrant: bool,
    callee: &str,
) -> Result<(), ParadigmDiag> {
    if mutated_fields_open && invokes_observable_port_or_reentrant {
        Err(ParadigmDiag {
            code: ERR_E_VER_INVARIANT_BROKEN_AT_CALL.to_string(),
            message: format!(
                "cannot call `{callee}` while entity fields are mid-mutation before invariants close"
            ),
            witness: "complete all `<-`/`+=`/`-=` field transitions before calling external ports"
                .to_string(),
        })
    } else {
        Ok(())
    }
}

///
///   Scoped `port`/`bind` closures are strictly 2nd-class (non-escaping).
pub fn check_scoped_closure_non_escape(
    captures_scoped_port: bool,
    escapes_lexical_scope: bool,
    closure_name: &str,
) -> Result<(), ParadigmDiag> {
    if captures_scoped_port && escapes_lexical_scope {
        Err(ParadigmDiag {
            code: ERR_E_EFF_CLOSURE_ESCAPE.to_string(),
            message: format!(
                "closure `{closure_name}` captures a scoped `port`/`bind` capability and cannot escape"
            ),
            witness: "consume the closure synchronously inside its `bind` scope".to_string(),
        })
    } else {
        Ok(())
    }
}

///
///   Cross-suspension `StaleView<E>` decay blocks state-dependent mutations after suspend.
pub fn check_stale_view_after_suspend(
    crossed_suspension_point: bool,
    attempts_state_mutation: bool,
    binding_name: &str,
) -> Result<(), ParadigmDiag> {
    if crossed_suspension_point && attempts_state_mutation {
        Err(ParadigmDiag {
            code: ERR_E_TYP_STALE_AFTER_SUSPEND.to_string(),
            message: format!(
                "binding `{binding_name}` decayed to `StaleView` across suspending `port` call"
            ),
            witness: "re-read or CAS-verify the entity before mutating".to_string(),
        })
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TaintLevel {
    Clean,
    Untrusted,
    Secret,
}

///
///   String interpolation taint homomorphism: blocks `Secret`, lifts `Untrusted`.
pub fn check_string_interpolation_taint(
    slot_taints: &[TaintLevel],
) -> Result<TaintLevel, ParadigmDiag> {
    let mut out = TaintLevel::Clean;
    for (idx, t) in slot_taints.iter().enumerate() {
        match t {
            TaintLevel::Secret => {
                return Err(ParadigmDiag {
                    code: ERR_E_SEC_SECRET_IN_INTERP.to_string(),
                    message: format!(
                        "interpolation slot #{idx} contains `Secret<T>` (forbidden by TINI)"
                    ),
                    witness: "redact or route Secret<T> exclusively through a SecretSink port"
                        .to_string(),
                });
            }
            TaintLevel::Untrusted => out = TaintLevel::Untrusted,
            TaintLevel::Clean => {}
        }
    }
    Ok(out)
}

///
///   Separation-logic frame rule footprint slicer: returns ONLY laws whose free variables
///    intersect `mutated_fields`.
pub fn slice_impacted_laws(
    laws_free_vars: &BTreeMap<String, BTreeSet<String>>,
    mutated_fields: &BTreeSet<String>,
) -> BTreeSet<String> {
    laws_free_vars
        .iter()
        .filter(|(_, fvs)| !fvs.is_disjoint(mutated_fields))
        .map(|(law_id, _)| law_id.clone())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EvidenceLevel {
    Draft,
    Guarded,
    Dst,
    Proven,
}

///
///   Monotone evidence-lattice meet (`Proven > Dst > Guarded > Draft`) preventing `decide` laundering.
pub fn compute_effective_evidence(
    self_ev: EvidenceLevel,
    transitive_callees: &[EvidenceLevel],
    strict_proven_required: bool,
) -> Result<EvidenceLevel, ParadigmDiag> {
    let mut effective = self_ev;
    for &c in transitive_callees {
        if c < effective {
            effective = c;
        }
    }
    if strict_proven_required && effective < EvidenceLevel::Proven {
        return Err(ParadigmDiag {
            code: ERR_E_VER_PROOF_LAUNDERING.to_string(),
            message: format!(
                "effective evidence is `{effective:?}` due to transitive `decide` or unproved callee"
            ),
            witness: "resolve all transitive `decide` holes before `--strict` Proven certification"
                .to_string(),
        });
    }
    Ok(effective)
}

///
///   Zone A `schema.lock` strict layout widening gate.
pub fn check_zone_a_layout_lock(
    locked_bytes: usize,
    current_bytes: usize,
    strict_mode: bool,
    entity_name: &str,
) -> Result<(), ParadigmDiag> {
    if strict_mode && current_bytes > locked_bytes {
        Err(ParadigmDiag {
            code: ERR_E_OWN_LAYOUT_WIDENED.to_string(),
            message: format!(
                "Zone A entity `{entity_name}` widened from {locked_bytes}B to {current_bytes}B against schema.lock"
            ),
            witness: "tighten `always`/`keep` bounds or run `giftc migrate` to approve ABI change"
                .to_string(),
        })
    } else {
        Ok(())
    }
}

///
///   Pure-value method discipline: forbids mutating receiver methods (all mutations must use `<-`).
pub fn check_pure_value_method_discipline(
    method_name: &str,
    mutates_receiver_in_place: bool,
) -> Result<(), ParadigmDiag> {
    if mutates_receiver_in_place {
        Err(ParadigmDiag {
            code: ERR_E_OWN_MUTATING_METHOD_FORBIDDEN.to_string(),
            message: format!(
                "method `.{method_name}(...)` mutates its receiver; Gift methods are 100% pure-value"
            ),
            witness: format!(
                "rewrite as `target <- target.{method_name}(...)` (Perceus in-place reuse)"
            ),
        })
    } else {
        Ok(())
    }
}

///
///   Dependent interval index bounds erasure (`0 <= idx < len`).
pub fn check_proven_index_bounds(
    idx_min: i128,
    idx_max: i128,
    collection_len: i128,
) -> Result<(), ParadigmDiag> {
    if idx_min >= 0 && idx_max < collection_len {
        Ok(())
    } else {
        Err(ParadigmDiag {
            code: ERR_E_VER_INDEX_UNPROVED.to_string(),
            message: format!(
                "index range [{idx_min}..={idx_max}] not proved within 0..{collection_len}"
            ),
            witness: r#"add `check 0 <= idx < list.len() else { Err("oob")? }` before indexing"#
                .to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ten_final_paradigm_checkers_enforce_soundness() {
        assert!(check_single_placeholder_arg(1).is_ok());
        assert_eq!(
            check_single_placeholder_arg(2).unwrap_err().code,
            ERR_E_SYN_MULTI_PLACEHOLDER
        );

        assert!(check_flat_guard_else_type(ControlType::Never).is_ok());
        assert_eq!(
            check_flat_guard_else_type(ControlType::Value)
                .unwrap_err()
                .code,
            ERR_E_TYP_GUARD_MUST_BE_NEVER
        );

        assert!(check_when_without_else(ControlType::Unit).is_ok());
        assert_eq!(
            check_when_without_else(ControlType::Value)
                .unwrap_err()
                .code,
            ERR_E_TYP_WHEN_MISSING_ELSE
        );

        assert_eq!(
            check_intra_transition_atomicity(true, true, "Ledger.record_tx")
                .unwrap_err()
                .code,
            ERR_E_VER_INVARIANT_BROKEN_AT_CALL
        );
        assert_eq!(
            check_scoped_closure_non_escape(true, true, "f")
                .unwrap_err()
                .code,
            ERR_E_EFF_CLOSURE_ESCAPE
        );
        assert_eq!(
            check_stale_view_after_suspend(true, true, "order")
                .unwrap_err()
                .code,
            ERR_E_TYP_STALE_AFTER_SUSPEND
        );

        assert_eq!(
            check_string_interpolation_taint(&[TaintLevel::Clean, TaintLevel::Untrusted]).unwrap(),
            TaintLevel::Untrusted
        );
        assert_eq!(
            check_string_interpolation_taint(&[TaintLevel::Secret])
                .unwrap_err()
                .code,
            ERR_E_SEC_SECRET_IN_INTERP
        );

        let mut laws = BTreeMap::new();
        laws.insert(
            "law_balance".to_string(),
            BTreeSet::from(["buyer".to_string(), "seller".to_string()]),
        );
        laws.insert("law_note".to_string(), BTreeSet::from(["memo".to_string()]));
        let touched = slice_impacted_laws(&laws, &BTreeSet::from(["memo".to_string()]));
        assert_eq!(touched, BTreeSet::from(["law_note".to_string()]));

        assert_eq!(
            compute_effective_evidence(EvidenceLevel::Proven, &[EvidenceLevel::Draft], true)
                .unwrap_err()
                .code,
            ERR_E_VER_PROOF_LAUNDERING
        );
        assert_eq!(
            check_zone_a_layout_lock(3, 24, true, "Escrow3")
                .unwrap_err()
                .code,
            ERR_E_OWN_LAYOUT_WIDENED
        );
    }
}
