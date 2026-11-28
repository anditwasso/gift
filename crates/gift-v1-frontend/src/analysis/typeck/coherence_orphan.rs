// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! RFC-2451 Ordered Covered-Type Coherence & Orphan Rule Checker for Gift v1.
//!
//! 1:1 correspondence with Lean 4 `Gift11` & Vol. 2 §5:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Orphan rule enforcement (`E-COH-ORPHAN-IMPL`):
//!   `decl_crate == trait_owner || decl_crate == type_owner`
//!
//!   Ordered covered-type ownership tie-break & global uniqueness of
//!   `(trait_id, target_type)` across all crates (`E-COH-OVERLAP-IMPL`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code emitted when a crate implements a foreign trait for a foreign type.
pub const ERR_COH_ORPHAN_IMPL: &str = "E-COH-ORPHAN-IMPL";

/// Error code emitted when two implementations overlap on the same `(trait_id, target_type)`.
pub const ERR_COH_OVERLAP_IMPL: &str = "E-COH-OVERLAP-IMPL";

/// Structured error kind for coherence and orphan checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CoherenceErrorKind {
    OrphanImpl,
    OverlapImpl,
}

/// Deterministic diagnostic returned by the coherence and orphan checker.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CoherenceDiag {
    pub code: String,
    pub kind: CoherenceErrorKind,
    pub message: String,
    pub decl_crate: String,
    pub trait_id: String,
    pub target_type: String,
    pub conflicting_crate: Option<String>,
}

impl CoherenceDiag {
    pub fn orphan(decl: &ImplDecl) -> Self {
        Self {
            code: ERR_COH_ORPHAN_IMPL.to_owned(),
            kind: CoherenceErrorKind::OrphanImpl,
            message: format!(
                "orphan impl in crate `{}`: trait `{}` (owned by `{}`) cannot be implemented for foreign type `{}` (owned by `{}`)",
                decl.decl_crate, decl.trait_id, decl.trait_owner, decl.target_type, decl.type_owner,
            ),
            decl_crate: decl.decl_crate.clone(),
            trait_id: decl.trait_id.clone(),
            target_type: decl.target_type.clone(),
            conflicting_crate: None,
        }
    }

    pub fn orphan_covered(
        decl_crate: impl Into<String>,
        trait_id: impl Into<String>,
        target_type: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        let decl_crate = decl_crate.into();
        let trait_id = trait_id.into();
        let target_type = target_type.into();
        let reason = reason.into();
        Self {
            code: ERR_COH_ORPHAN_IMPL.to_owned(),
            kind: CoherenceErrorKind::OrphanImpl,
            message: format!(
                "orphan impl in crate `{}` for `({}, {})`: {}",
                decl_crate, trait_id, target_type, reason
            ),
            decl_crate,
            trait_id,
            target_type,
            conflicting_crate: None,
        }
    }

    pub fn overlap(existing: &ImplDecl, duplicate: &ImplDecl, preferred_owner: &str) -> Self {
        Self {
            code: ERR_COH_OVERLAP_IMPL.to_owned(),
            kind: CoherenceErrorKind::OverlapImpl,
            message: format!(
                "overlapping impl for trait `{}` on type `{}`: crate `{}` conflicts with existing impl in crate `{}` (ordered covered-type ownership tie-break favors `{}`)",
                duplicate.trait_id,
                duplicate.target_type,
                duplicate.decl_crate,
                existing.decl_crate,
                preferred_owner,
            ),
            decl_crate: duplicate.decl_crate.clone(),
            trait_id: duplicate.trait_id.clone(),
            target_type: duplicate.target_type.clone(),
            conflicting_crate: Some(existing.decl_crate.clone()),
        }
    }
}

impl fmt::Display for CoherenceDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for CoherenceDiag {}

/// A trait/effect implementation declaration anchored to its declaring crate and owners.
///
/// Mirrors Lean 4 `Gift11.ImplDecl`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ImplDecl {
    pub decl_crate: String,
    pub trait_id: String,
    pub trait_owner: String,
    pub target_type: String,
    pub type_owner: String,
}

/// Ownership basis under the orphan rule and RFC-2451 ordered covered-type tie-break.
///
/// Ordering reflects canonical ownership precedence:
/// `BothOwned` > `TypeOwner` (covered target type owner) > `TraitOwner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OwnershipBasis {
    BothOwned,
    TypeOwner,
    TraitOwner,
}

/// Canonical `(trait_id, target_type)` key in the global coherence table.
pub type CoherenceKey = (String, String);

/// Verified global coherence entry for a single `(trait_id, target_type)` pair.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CoherenceEntry {
    pub decl: ImplDecl,
    pub basis: OwnershipBasis,
}

/// Deterministic whole-program coherence index backed strictly by `BTreeMap`/`BTreeSet`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoherenceIndex {
    pub entries: BTreeMap<CoherenceKey, CoherenceEntry>,
    pub participating_crates: BTreeSet<String>,
}

/// Checks the core orphan rule for a single `ImplDecl` and classifies its ownership basis.
///
/// Enforces: `decl_crate == trait_owner || decl_crate == type_owner`.
/// Rejects foreign trait on foreign type with `E-COH-ORPHAN-IMPL`.
pub fn check_orphan_rule(decl: &ImplDecl) -> Result<OwnershipBasis, CoherenceDiag> {
    let owns_trait = decl.decl_crate == decl.trait_owner;
    let owns_type = decl.decl_crate == decl.type_owner;

    match (owns_trait, owns_type) {
        (true, true) => Ok(OwnershipBasis::BothOwned),
        (false, true) => Ok(OwnershipBasis::TypeOwner),
        (true, false) => Ok(OwnershipBasis::TraitOwner),
        (false, false) => Err(CoherenceDiag::orphan(decl)),
    }
}

/// Resolves the canonical owner under RFC-2451 ordered covered-type tie-break.
///
/// When both `trait_owner` and `type_owner` are distinct crates, the covered
/// `type_owner` holds primary local-type tie-break precedence; when identical,
/// that single crate is the unique owner.
pub fn covered_type_tie_break_owner(decl: &ImplDecl) -> &str {
    if decl.type_owner == decl.trait_owner {
        &decl.trait_owner
    } else {
        &decl.type_owner
    }
}

/// Verifies global coherence across all `ImplDecl`s and returns the populated `CoherenceIndex`.
///
///
///   Pass 1 (Orphan Rule): Every declaration must satisfy
///    `decl_crate == trait_owner || decl_crate == type_owner` (`E-COH-ORPHAN-IMPL`).
///
///   Pass 2 (Global Overlap & Ordered Covered-Type Tie-Break): Enforces zero duplicate
///    `(trait_id, target_type)` across all crates (`E-COH-OVERLAP-IMPL`).
pub fn verify_global_coherence_index(impls: &[ImplDecl]) -> Result<CoherenceIndex, CoherenceDiag> {
    let mut index = CoherenceIndex::default();

    // Pass 1: Enforce orphan rule on every declaration first so orphan violations
    // are never masked by overlap errors.
    let mut validated: Vec<(&ImplDecl, OwnershipBasis)> = Vec::with_capacity(impls.len());
    for decl in impls {
        let basis = check_orphan_rule(decl)?;
        validated.push((decl, basis));
    }

    // Pass 2: Enforce zero duplicate (trait_id, target_type) across all crates,
    // recording deterministic covered-type ownership tie-break diagnostics on conflict.
    for (decl, basis) in validated {
        let key: CoherenceKey = (decl.trait_id.clone(), decl.target_type.clone());
        if let Some(existing) = index.entries.get(&key) {
            let preferred = covered_type_tie_break_owner(&existing.decl);
            return Err(CoherenceDiag::overlap(&existing.decl, decl, preferred));
        }

        index.participating_crates.insert(decl.decl_crate.clone());
        index.entries.insert(
            key,
            CoherenceEntry {
                decl: decl.clone(),
                basis,
            },
        );
    }

    Ok(index)
}

/// Verifies global RFC-2451 coherence and orphan rules across all declarations.
///
/// 1:1 entry point with Lean 4 `Gift11.verify_global_coherence`:
///
///   Rejects any foreign trait on foreign type with `E-COH-ORPHAN-IMPL`.
///
///   Rejects any duplicate `(trait_id, target_type)` across crates with `E-COH-OVERLAP-IMPL`.
pub fn verify_global_coherence(impls: &[ImplDecl]) -> Result<(), CoherenceDiag> {
    verify_global_coherence_index(impls).map(|_| ())
}

// ============================================================================
// RFC-2451 Ordered Covered-Type Parameter Sequence Scan (Vol. 2 §5)
// ============================================================================

/// A type argument in an ordered RFC-2451 covered-type scan `[T_0, T_1, ..., T_n]`.
///
/// Note: Gift has an empty `@fundamental` set for data wrappers (`Option`, `List`,
/// `Result`, `Box` are NOT fundamental), so nominal head ownership is strictly
/// determined by `owner_crate`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CoveredTypeTerm {
    /// An uncovered type parameter (e.g., `T` or an associated/opaque projection).
    UncoveredParam(String),
    /// A nominal type constructor owned by `owner_crate` with ordered type arguments.
    Nominal {
        type_name: String,
        owner_crate: String,
        args: Vec<CoveredTypeTerm>,
    },
}

impl CoveredTypeTerm {
    /// Returns `true` iff this term is an uncovered type parameter at the top level.
    pub fn is_uncovered_param(&self) -> bool {
        matches!(self, Self::UncoveredParam(_))
    }

    /// Returns `true` iff this term is a local nominal type owned by `crate_id`.
    /// Because Gift's `@fundamental` set is empty, only the outermost nominal head
    /// confers locality.
    pub fn is_local_to(&self, crate_id: &str) -> bool {
        match self {
            Self::UncoveredParam(_) => false,
            Self::Nominal { owner_crate, .. } => owner_crate == crate_id,
        }
    }

    /// Returns `true` iff this term contains any uncovered type parameter anywhere
    /// inside it (used to verify preceding arguments `T_0..T_{k-1}` are covered).
    pub fn contains_uncovered_param(&self) -> bool {
        match self {
            Self::UncoveredParam(_) => true,
            Self::Nominal { args, .. } => args.iter().any(Self::contains_uncovered_param),
        }
    }
}

/// Ordered multi-parameter implementation subject to RFC-2451 covered-type scanning:
/// `impl Trait<T_1..T_n> for T_0` represented as `ordered_types = [T_0, T_1, ..., T_n]`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OrderedCoveredImpl {
    pub decl_crate: String,
    pub trait_id: String,
    pub trait_owner: String,
    pub canonical_target: String,
    pub ordered_types: Vec<CoveredTypeTerm>,
}

/// Evaluates the RFC-2451 ordered covered-type orphan rule on `ordered_types = [T_0..T_n]`.
///
/// Valid iff:
///
///   `decl_crate == trait_owner`, OR
///
///   There exists `k` in `0..ordered_types.len()` such that:
///
///   `ordered_types[k].is_local_to(&decl_crate)`, AND
///
///   Every preceding `ordered_types[0..k]` contains NO uncovered type parameter.
pub fn check_rfc2451_ordered_covered_orphan(
    decl: &OrderedCoveredImpl,
) -> Result<OwnershipBasis, CoherenceDiag> {
    let owns_trait = decl.decl_crate == decl.trait_owner;

    let mut found_local_covered = false;
    let mut blocked_by_uncovered: Option<String> = None;

    for term in &decl.ordered_types {
        if term.is_local_to(&decl.decl_crate) {
            found_local_covered = true;
            break;
        }
        if term.is_uncovered_param() {
            if let CoveredTypeTerm::UncoveredParam(name) = term {
                blocked_by_uncovered = Some(name.clone());
            }
            break;
        }
        if term.contains_uncovered_param() {
            blocked_by_uncovered = Some("<uncovered-param>".to_owned());
            break;
        }
    }

    match (owns_trait, found_local_covered) {
        (true, true) => Ok(OwnershipBasis::BothOwned),
        (false, true) => Ok(OwnershipBasis::TypeOwner),
        (true, false) => Ok(OwnershipBasis::TraitOwner),
        (false, false) => {
            let reason = match blocked_by_uncovered {
                Some(param) => format!(
                    "uncovered type parameter `{}` precedes any local covered type",
                    param
                ),
                None => "no local covered type found in ordered type arguments".to_owned(),
            };
            Err(CoherenceDiag::orphan_covered(
                decl.decl_crate.clone(),
                decl.trait_id.clone(),
                decl.canonical_target.clone(),
                reason,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_decl(
        decl_crate: &str,
        trait_id: &str,
        trait_owner: &str,
        target_type: &str,
        type_owner: &str,
    ) -> ImplDecl {
        ImplDecl {
            decl_crate: decl_crate.to_owned(),
            trait_id: trait_id.to_owned(),
            trait_owner: trait_owner.to_owned(),
            target_type: target_type.to_owned(),
            type_owner: type_owner.to_owned(),
        }
    }

    #[test]
    fn allows_local_trait_on_local_type() {
        let impls = [mk_decl("app", "Display", "app", "Money", "app")];
        assert!(verify_global_coherence(&impls).is_ok());
    }

    #[test]
    fn allows_local_trait_on_foreign_type_and_foreign_trait_on_local_type() {
        let impls = [
            mk_decl("crate_a", "TraitA", "crate_a", "ForeignType", "crate_b"),
            mk_decl("crate_b", "StdEq", "std", "LocalType", "crate_b"),
        ];
        let idx = verify_global_coherence_index(&impls).expect("must be coherent");
        assert_eq!(idx.entries.len(), 2);
        assert_eq!(
            idx.entries[&("TraitA".to_owned(), "ForeignType".to_owned())].basis,
            OwnershipBasis::TraitOwner
        );
        assert_eq!(
            idx.entries[&("StdEq".to_owned(), "LocalType".to_owned())].basis,
            OwnershipBasis::TypeOwner
        );
    }

    #[test]
    fn rejects_foreign_trait_on_foreign_type_orphan() {
        let impls = [mk_decl(
            "crate_c",
            "StdDisplay",
            "std",
            "DepMoney",
            "crate_b",
        )];
        let err = verify_global_coherence(&impls).expect_err("must reject orphan impl");
        assert_eq!(err.code, ERR_COH_ORPHAN_IMPL);
        assert_eq!(err.kind, CoherenceErrorKind::OrphanImpl);
        assert_eq!(err.decl_crate, "crate_c");
    }

    #[test]
    fn rejects_same_crate_duplicate_impl_overlap() {
        let impls = [
            mk_decl("crate_a", "Eq", "std", "Account", "crate_a"),
            mk_decl("crate_a", "Eq", "std", "Account", "crate_a"),
        ];
        let err = verify_global_coherence(&impls).expect_err("must reject duplicate impl");
        assert_eq!(err.code, ERR_COH_OVERLAP_IMPL);
        assert_eq!(err.kind, CoherenceErrorKind::OverlapImpl);
        assert_eq!(err.conflicting_crate.as_deref(), Some("crate_a"));
    }

    #[test]
    fn rejects_cross_crate_overlap_between_trait_owner_and_type_owner() {
        let impls = [
            mk_decl("crate_trait", "Codec", "crate_trait", "Order", "crate_type"),
            mk_decl("crate_type", "Codec", "crate_trait", "Order", "crate_type"),
        ];
        let err = verify_global_coherence(&impls).expect_err("must reject cross-crate overlap");
        assert_eq!(err.code, ERR_COH_OVERLAP_IMPL);
        assert_eq!(err.kind, CoherenceErrorKind::OverlapImpl);
        assert_eq!(err.decl_crate, "crate_type");
        assert_eq!(err.conflicting_crate.as_deref(), Some("crate_trait"));
    }

    #[test]
    fn rfc2451_ordered_covered_scan_into_rules() {
        // pkg_b: `Into<DepErr, MyErr>` -> legal (DepErr is concrete/covered, MyErr is local)
        let legal = OrderedCoveredImpl {
            decl_crate: "pkg_b".to_owned(),
            trait_id: "std.prim.Into".to_owned(),
            trait_owner: "std.prim".to_owned(),
            canonical_target: "Into<DepErr, MyErr>".to_owned(),
            ordered_types: vec![
                CoveredTypeTerm::Nominal {
                    type_name: "DepErr".to_owned(),
                    owner_crate: "pkg_a".to_owned(),
                    args: vec![],
                },
                CoveredTypeTerm::Nominal {
                    type_name: "MyErr".to_owned(),
                    owner_crate: "pkg_b".to_owned(),
                    args: vec![],
                },
            ],
        };
        assert_eq!(
            check_rfc2451_ordered_covered_orphan(&legal),
            Ok(OwnershipBasis::TypeOwner)
        );

        // pkg_b: `Into<T, MyErr>` -> rejected (uncovered type param `T` precedes local `MyErr`)
        let illegal = OrderedCoveredImpl {
            decl_crate: "pkg_b".to_owned(),
            trait_id: "std.prim.Into".to_owned(),
            trait_owner: "std.prim".to_owned(),
            canonical_target: "Into<T, MyErr>".to_owned(),
            ordered_types: vec![
                CoveredTypeTerm::UncoveredParam("T".to_owned()),
                CoveredTypeTerm::Nominal {
                    type_name: "MyErr".to_owned(),
                    owner_crate: "pkg_b".to_owned(),
                    args: vec![],
                },
            ],
        };
        let err = check_rfc2451_ordered_covered_orphan(&illegal)
            .expect_err("uncovered param before local type must fail");
        assert_eq!(err.code, ERR_COH_ORPHAN_IMPL);
    }

    #[test]
    fn rfc2451_non_fundamental_wrapper_is_foreign() {
        // `Option<MyType>` in pkg_b for foreign trait -> rejected (Option is NOT fundamental)
        let wrapped = OrderedCoveredImpl {
            decl_crate: "pkg_b".to_owned(),
            trait_id: "std.Display".to_owned(),
            trait_owner: "std".to_owned(),
            canonical_target: "Option<MyType>".to_owned(),
            ordered_types: vec![CoveredTypeTerm::Nominal {
                type_name: "Option".to_owned(),
                owner_crate: "std".to_owned(),
                args: vec![CoveredTypeTerm::Nominal {
                    type_name: "MyType".to_owned(),
                    owner_crate: "pkg_b".to_owned(),
                    args: vec![],
                }],
            }],
        };
        let err = check_rfc2451_ordered_covered_orphan(&wrapped)
            .expect_err("non-fundamental foreign wrapper must fail orphan check");
        assert_eq!(err.code, ERR_COH_ORPHAN_IMPL);
    }
}
