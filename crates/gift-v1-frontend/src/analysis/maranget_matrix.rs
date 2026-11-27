// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Nested Maranget Pattern-Matrix Exhaustiveness & Redundancy Checker for Gift v1.0.
//!
//! 1:1 Rust realization of Lean 4 `Gift28` (Luc Maranget, *"Warnings for pattern matching"*,
//! JFP 2007):
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Closed finite ADT constructor signatures (`TypeSig`) with nested sub-patterns (`Pat`)
//! - Exact matrix specialization `S(c, P)` (`specialize_matrix`), default matrix `D(P)`
//!   (`default_matrix`), and usefulness predicate `U(P, q)` (`is_useful` / `is_useful_typed`)
//! - Exhaustiveness check emitting `E-PAT-NON-EXHAUSTIVE` with a deterministic counterexample
//!   witness when `!is_useful(sigs, arms, &[Pat::Wild])` is false
//! - Arm-by-arm redundancy check emitting `W-PAT-REDUNDANT` for every arm `i` where
//!   `!is_useful(sigs, &arms[..i], &[arms[i]])`

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code emitted when a match expression fails exhaustiveness checking.
pub const ERR_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";

/// Warning code emitted when a match arm is unreachable / redundant.
pub const WARN_PAT_REDUNDANT: &str = "W-PAT-REDUNDANT";

// ============================================================================
// Section 1: Patterns & Closed Finite ADT Signatures (Gift28 Section 1)
// ============================================================================

/// Nested pattern syntax for closed finite algebraic data types, matching Lean 4 `Gift28.Pat`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Pat {
    /// Wildcard pattern `_` matching any value of its column's type.
    Wild,
    /// Constructor pattern `C(p_1, ..., p_k)` matching constructor `name` with sub-patterns `sub`.
    Ctor { name: String, sub: Vec<Pat> },
}

impl Pat {
    /// Constructs a wildcard pattern `_`.
    pub fn wild() -> Self {
        Self::Wild
    }

    /// Constructs a constructor pattern `name(sub...)`.
    pub fn ctor(name: impl Into<String>, sub: Vec<Pat>) -> Self {
        Self::Ctor {
            name: name.into(),
            sub,
        }
    }

    /// Constructs a nullary (0-arity) constructor pattern `name`.
    pub fn unit_ctor(name: impl Into<String>) -> Self {
        Self::Ctor {
            name: name.into(),
            sub: Vec::new(),
        }
    }
}

impl fmt::Display for Pat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wild => f.write_str("_"),
            Self::Ctor { name, sub } => {
                f.write_str(name)?;
                if !sub.is_empty() {
                    f.write_str("(")?;
                    for (idx, p) in sub.iter().enumerate() {
                        if idx > 0 {
                            f.write_str(", ")?;
                        }
                        write!(f, "{p}")?;
                    }
                    f.write_str(")")?;
                }
                Ok(())
            }
        }
    }
}

/// A single row of patterns (one pattern per active column).
pub type PatRow = Vec<Pat>;

/// A pattern matrix `P` represented as a sequence of pattern rows.
pub type PatMatrix = Vec<PatRow>;

/// Closed finite ADT signature mapping each constructor name to its ordered list of field type names.
///
/// Matches Lean 4 `Gift28.TypeSig`. An empty `ctors` map models an uninhabited (void/never) type.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TypeSig {
    pub ctors: BTreeMap<String, Vec<String>>,
}

impl TypeSig {
    /// Creates an empty (uninhabited) ADT signature.
    pub fn new() -> Self {
        Self {
            ctors: BTreeMap::new(),
        }
    }

    /// Inserts a constructor and its ordered field type names, returning `self` for chaining.
    pub fn with_ctor(mut self, name: impl Into<String>, field_tys: Vec<String>) -> Self {
        self.ctors.insert(name.into(), field_tys);
        self
    }

    /// Returns the arity of constructor `name`, if it belongs to this signature.
    pub fn arity(&self, name: &str) -> Option<usize> {
        self.ctors.get(name).map(Vec::len)
    }

    /// Returns `true` if every constructor of this closed signature appears in `present`.
    pub fn is_complete(&self, present: &BTreeSet<&str>) -> bool {
        self.ctors
            .keys()
            .all(|ctor_name| present.contains(ctor_name.as_str()))
    }
}

/// Deterministic map of nominal type names to their closed finite ADT signatures.
pub type TypeSigs = BTreeMap<String, TypeSig>;

// ============================================================================
// Section 2: Matrix Operations S(c, P) & D(P) (Gift28 Section 2)
// ============================================================================

/// Collects the deterministic set of constructor names appearing in column 0 of `matrix`.
pub fn head_constructors(matrix: &[PatRow]) -> BTreeSet<&str> {
    let mut ctors = BTreeSet::new();
    for row in matrix {
        if let Some(Pat::Ctor { name, .. }) = row.first() {
            ctors.insert(name.as_str());
        }
    }
    ctors
}

/// Specializes a single pattern row with respect to constructor `ctor_name` of arity `arity`.
///
/// Mirrors Maranget's `S(c, p)` / Lean 4 `Gift28.specializeRow`:
/// - `[C(r_1, ..., r_a), p_2, ..., p_n]` with `C == ctor_name` and `a == arity`
///   -> `Some([r_1, ..., r_a, p_2, ..., p_n])`
/// - `[C'(...), p_2, ..., p_n]` with `C' != ctor_name` (or mismatched arity)
///   -> `None`
/// - `[_, p_2, ..., p_n]`
///   -> `Some([_, ..., _ (arity times), p_2, ..., p_n])`
pub fn specialize_row(row: &[Pat], ctor_name: &str, arity: usize) -> Option<PatRow> {
    let (head, tail) = row.split_first()?;
    match head {
        Pat::Wild => {
            let mut out = Vec::with_capacity(arity + tail.len());
            out.resize(arity, Pat::Wild);
            out.extend_from_slice(tail);
            Some(out)
        }
        Pat::Ctor { name, sub } if name == ctor_name && sub.len() == arity => {
            let mut out = Vec::with_capacity(arity + tail.len());
            out.extend_from_slice(sub);
            out.extend_from_slice(tail);
            Some(out)
        }
        Pat::Ctor { .. } => None,
    }
}

/// Specializes a pattern matrix `P` with respect to constructor `ctor_name` of arity `arity`.
///
/// Mirrors Maranget's `S(c, P)` / Lean 4 `Gift28.specializeMatrix`.
pub fn specialize_matrix(matrix: &[PatRow], ctor_name: &str, arity: usize) -> PatMatrix {
    matrix
        .iter()
        .filter_map(|row| specialize_row(row, ctor_name, arity))
        .collect()
}

/// Computes the default matrix `D(P)` by retaining only rows whose first pattern is `Pat::Wild`
/// and dropping their first column.
///
/// Mirrors Maranget's `D(P)` / Lean 4 `Gift28.defaultMatrix`.
pub fn default_matrix(matrix: &[PatRow]) -> PatMatrix {
    matrix
        .iter()
        .filter_map(|row| match row.split_first() {
            Some((Pat::Wild, tail)) => Some(tail.to_vec()),
            _ => None,
        })
        .collect()
}

// ============================================================================
// Section 3: Exact Maranget Usefulness Algorithm U(P, q) (Gift28 Section 3)
// ============================================================================

/// Finds a closed `TypeSig` in `sigs` whose constructor set is non-empty and exactly equals
/// `head_ctors`, indicating that column 0 of the matrix forms a complete signature.
fn find_complete_sig<'a>(sigs: &'a TypeSigs, head_ctors: &BTreeSet<&str>) -> Option<&'a TypeSig> {
    if head_ctors.is_empty() {
        return None;
    }
    sigs.values()
        .find(|sig| sig.ctors.len() == head_ctors.len() && sig.is_complete(head_ctors))
}

/// Exact Maranget usefulness predicate `U(P, q)` (1:1 with Lean 4 `Gift28.isUseful`).
///
/// Returns `true` iff pattern vector `row` matches at least one value not already matched
/// by any row in `matrix`, under the closed finite ADT signatures in `sigs`.
pub fn is_useful(sigs: &TypeSigs, matrix: &[PatRow], row: &[Pat]) -> bool {
    let Some((head, tail)) = row.split_first() else {
        // Base case (0 columns): useful iff P has no rows.
        return matrix.is_empty();
    };

    match head {
        Pat::Ctor { name, sub } => {
            let arity = sub.len();
            let sub_matrix = specialize_matrix(matrix, name, arity);
            let mut sub_row = Vec::with_capacity(arity + tail.len());
            sub_row.extend_from_slice(sub);
            sub_row.extend_from_slice(tail);
            is_useful(sigs, &sub_matrix, &sub_row)
        }
        Pat::Wild => {
            let head_ctors = head_constructors(matrix);
            if let Some(sig) = find_complete_sig(sigs, &head_ctors) {
                for (ctor_name, field_tys) in &sig.ctors {
                    let arity = field_tys.len();
                    let sub_matrix = specialize_matrix(matrix, ctor_name, arity);
                    let mut sub_row = Vec::with_capacity(arity + tail.len());
                    sub_row.resize(arity, Pat::Wild);
                    sub_row.extend_from_slice(tail);
                    if is_useful(sigs, &sub_matrix, &sub_row) {
                        return true;
                    }
                }
                false
            } else {
                let def_matrix = default_matrix(matrix);
                is_useful(sigs, &def_matrix, tail)
            }
        }
    }
}

/// Resolves the field type names for constructor `ctor_name` of arity `arity` at column type
/// `col_ty`, falling back gracefully if `col_ty` is open/unregistered.
fn resolve_field_types(
    sigs: &TypeSigs,
    col_ty: Option<&str>,
    ctor_name: &str,
    arity: usize,
) -> Vec<String> {
    if let Some(ty_name) = col_ty {
        if let Some(sig) = sigs.get(ty_name) {
            if let Some(fields) = sig.ctors.get(ctor_name) {
                if fields.len() == arity {
                    return fields.clone();
                }
            }
        }
    }
    for sig in sigs.values() {
        if let Some(fields) = sig.ctors.get(ctor_name) {
            if fields.len() == arity {
                return fields.clone();
            }
        }
    }
    vec![String::new(); arity]
}

/// Type-directed Maranget usefulness predicate `U_typed(P, q)` carrying explicit column types.
///
/// Agrees identically with [`is_useful`] on all inhabited nominal ADTs with distinct constructor
/// names, and additionally handles:
/// - uninhabited (0-constructor) ADTs such as `Never` (empty match is exhaustive), and
/// - distinct nominal ADTs that happen to share a constructor name.
pub fn is_useful_typed(
    sigs: &TypeSigs,
    col_types: &[String],
    matrix: &[PatRow],
    row: &[Pat],
) -> bool {
    let Some((head, tail)) = row.split_first() else {
        return matrix.is_empty();
    };

    let head_ty = col_types.first().map(String::as_str);
    let tail_tys = col_types.get(1..).unwrap_or(&[]);

    match head {
        Pat::Ctor { name, sub } => {
            let arity = sub.len();
            let sub_matrix = specialize_matrix(matrix, name, arity);
            let mut sub_row = Vec::with_capacity(arity + tail.len());
            sub_row.extend_from_slice(sub);
            sub_row.extend_from_slice(tail);

            let field_tys = resolve_field_types(sigs, head_ty, name, arity);
            let mut sub_tys = Vec::with_capacity(arity + tail_tys.len());
            sub_tys.extend(field_tys);
            sub_tys.extend_from_slice(tail_tys);

            is_useful_typed(sigs, &sub_tys, &sub_matrix, &sub_row)
        }
        Pat::Wild => {
            let head_ctors = head_constructors(matrix);
            let complete_sig = head_ty
                .and_then(|ty_name| sigs.get(ty_name))
                .filter(|sig| sig.is_complete(&head_ctors))
                .or_else(|| find_complete_sig(sigs, &head_ctors));

            if let Some(sig) = complete_sig {
                for (ctor_name, field_tys) in &sig.ctors {
                    let arity = field_tys.len();
                    let sub_matrix = specialize_matrix(matrix, ctor_name, arity);
                    let mut sub_row = Vec::with_capacity(arity + tail.len());
                    sub_row.resize(arity, Pat::Wild);
                    sub_row.extend_from_slice(tail);

                    let mut sub_tys = Vec::with_capacity(arity + tail_tys.len());
                    sub_tys.extend_from_slice(field_tys);
                    sub_tys.extend_from_slice(tail_tys);

                    if is_useful_typed(sigs, &sub_tys, &sub_matrix, &sub_row) {
                        return true;
                    }
                }
                false
            } else {
                let def_matrix = default_matrix(matrix);
                is_useful_typed(sigs, tail_tys, &def_matrix, tail)
            }
        }
    }
}

/// Deterministic Maranget witness extraction `I(P, q)` returning a concrete uncovered pattern
/// vector iff `is_useful_typed(sigs, col_types, matrix, row)` is `true`.
pub fn find_witness_typed(
    sigs: &TypeSigs,
    col_types: &[String],
    matrix: &[PatRow],
    row: &[Pat],
) -> Option<PatRow> {
    let Some((head, tail)) = row.split_first() else {
        return if matrix.is_empty() {
            Some(Vec::new())
        } else {
            None
        };
    };

    let head_ty = col_types.first().map(String::as_str);
    let tail_tys = col_types.get(1..).unwrap_or(&[]);

    match head {
        Pat::Ctor { name, sub } => {
            let arity = sub.len();
            let sub_matrix = specialize_matrix(matrix, name, arity);
            let mut sub_row = Vec::with_capacity(arity + tail.len());
            sub_row.extend_from_slice(sub);
            sub_row.extend_from_slice(tail);

            let field_tys = resolve_field_types(sigs, head_ty, name, arity);
            let mut sub_tys = Vec::with_capacity(arity + tail_tys.len());
            sub_tys.extend(field_tys);
            sub_tys.extend_from_slice(tail_tys);

            let mut w = find_witness_typed(sigs, &sub_tys, &sub_matrix, &sub_row)?;
            let tail_w = w.split_off(arity);
            let mut out = Vec::with_capacity(1 + tail_w.len());
            out.push(Pat::Ctor {
                name: name.clone(),
                sub: w,
            });
            out.extend(tail_w);
            Some(out)
        }
        Pat::Wild => {
            let head_ctors = head_constructors(matrix);
            let col_sig = head_ty.and_then(|ty_name| sigs.get(ty_name));
            let complete_sig = col_sig
                .filter(|sig| sig.is_complete(&head_ctors))
                .or_else(|| find_complete_sig(sigs, &head_ctors));

            if let Some(sig) = complete_sig {
                for (ctor_name, field_tys) in &sig.ctors {
                    let arity = field_tys.len();
                    let sub_matrix = specialize_matrix(matrix, ctor_name, arity);
                    let mut sub_row = Vec::with_capacity(arity + tail.len());
                    sub_row.resize(arity, Pat::Wild);
                    sub_row.extend_from_slice(tail);

                    let mut sub_tys = Vec::with_capacity(arity + tail_tys.len());
                    sub_tys.extend_from_slice(field_tys);
                    sub_tys.extend_from_slice(tail_tys);

                    if let Some(mut w) = find_witness_typed(sigs, &sub_tys, &sub_matrix, &sub_row) {
                        let tail_w = w.split_off(arity);
                        let mut out = Vec::with_capacity(1 + tail_w.len());
                        out.push(Pat::Ctor {
                            name: ctor_name.clone(),
                            sub: w,
                        });
                        out.extend(tail_w);
                        return Some(out);
                    }
                }
                None
            } else {
                let def_matrix = default_matrix(matrix);
                let tail_w = find_witness_typed(sigs, tail_tys, &def_matrix, tail)?;
                let mut head_w = Pat::Wild;
                if let Some(sig) = col_sig {
                    if !head_ctors.is_empty() {
                        if let Some((missing_ctor, field_tys)) = sig
                            .ctors
                            .iter()
                            .find(|(ctor_name, _)| !head_ctors.contains(ctor_name.as_str()))
                        {
                            head_w = Pat::Ctor {
                                name: missing_ctor.clone(),
                                sub: vec![Pat::Wild; field_tys.len()],
                            };
                        }
                    }
                }
                let mut out = Vec::with_capacity(1 + tail_w.len());
                out.push(head_w);
                out.extend(tail_w);
                Some(out)
            }
        }
    }
}

// ============================================================================
// Section 4: Top-Level Match Exhaustiveness & Redundancy Checker (Gift28 §4)
// ============================================================================

/// Severity of a pattern-matrix diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MatchDiagSeverity {
    Error,
    Warning,
}

/// Deterministic diagnostic emitted by [`check_match_matrix`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MatchDiag {
    pub code: String,
    pub severity: MatchDiagSeverity,
    pub arm_index: Option<usize>,
    pub message: String,
}

impl MatchDiag {
    /// Constructs a new `MatchDiag`.
    pub fn new(
        code: impl Into<String>,
        severity: MatchDiagSeverity,
        arm_index: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity,
            arm_index,
            message: message.into(),
        }
    }
}

/// Structured result of checking a match expression's arms against a root ADT type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchCheckReport {
    pub root_ty: String,
    pub exhaustive: bool,
    pub redundant_arm_indices: Vec<usize>,
    pub missing_witness: Option<Pat>,
    pub diagnostics: Vec<MatchDiag>,
}

impl MatchCheckReport {
    /// Returns `true` if the match is exhaustive and has zero redundant arms.
    pub fn is_clean(&self) -> bool {
        self.exhaustive && self.redundant_arm_indices.is_empty()
    }
}

/// Checks a single-scrutinee `match` expression on `root_ty` with ordered pattern `arms`:
/// - Exhaustiveness: `!is_useful_typed(sigs, &[root_ty], &matrix, &[Pat::Wild])`
///   (emits `E-PAT-NON-EXHAUSTIVE` with a missing witness when `false`).
/// - Redundancy: every arm index `i` where `!is_useful_typed(sigs, &[root_ty], &matrix[..i], &[arms[i]])`
///   is recorded in `redundant_arm_indices` and emits `W-PAT-REDUNDANT`.
pub fn check_match_matrix(sigs: &TypeSigs, root_ty: &str, arms: &[Pat]) -> MatchCheckReport {
    let col_types = vec![root_ty.to_string()];
    let mut prefix_matrix: PatMatrix = Vec::with_capacity(arms.len());
    let mut redundant_arm_indices = Vec::new();
    let mut diagnostics = Vec::new();

    for (idx, arm) in arms.iter().enumerate() {
        let row = [arm.clone()];
        if !is_useful_typed(sigs, &col_types, &prefix_matrix, &row) {
            redundant_arm_indices.push(idx);
            diagnostics.push(MatchDiag::new(
                WARN_PAT_REDUNDANT,
                MatchDiagSeverity::Warning,
                Some(idx),
                format!(
                    "redundant match arm #{idx} (`{arm}`) on type `{root_ty}` is already covered by earlier arms"
                ),
            ));
        }
        prefix_matrix.push(vec![arm.clone()]);
    }

    let wild_row = [Pat::Wild];
    let missing_witness = find_witness_typed(sigs, &col_types, &prefix_matrix, &wild_row)
        .and_then(|mut w| w.pop());
    let exhaustive = !is_useful_typed(sigs, &col_types, &prefix_matrix, &wild_row);

    if !exhaustive {
        let witness_desc = match &missing_witness {
            Some(w) => format!(" (e.g. `{w}`)"),
            None => String::new(),
        };
        diagnostics.push(MatchDiag::new(
            ERR_PAT_NON_EXHAUSTIVE,
            MatchDiagSeverity::Error,
            None,
            format!("non-exhaustive match on type `{root_ty}`: uncovered pattern{witness_desc}"),
        ));
    }

    MatchCheckReport {
        root_ty: root_ty.to_string(),
        exhaustive,
        redundant_arm_indices,
        missing_witness,
        diagnostics,
    }
}

// ============================================================================
// Section 5: Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn standard_sigs() -> TypeSigs {
        let mut sigs = TypeSigs::new();
        sigs.insert(
            "Bool".to_string(),
            TypeSig::new()
                .with_ctor("False", vec![])
                .with_ctor("True", vec![]),
        );
        sigs.insert(
            "OptionBool".to_string(),
            TypeSig::new()
                .with_ctor("None", vec![])
                .with_ctor("Some", vec!["Bool".to_string()]),
        );
        sigs.insert(
            "PairBool".to_string(),
            TypeSig::new().with_ctor("Pair", vec!["Bool".to_string(), "Bool".to_string()]),
        );
        sigs.insert(
            "ResultOptBool".to_string(),
            TypeSig::new()
                .with_ctor("Ok", vec!["OptionBool".to_string()])
                .with_ctor("Err", vec!["Bool".to_string()]),
        );
        sigs.insert("Never".to_string(), TypeSig::new());
        sigs
    }

    #[test]
    fn specialize_and_default_matrix_match_maranget() {
        let matrix = vec![
            vec![Pat::ctor("Some", vec![Pat::unit_ctor("True")]), Pat::Wild],
            vec![Pat::Wild, Pat::unit_ctor("False")],
            vec![Pat::unit_ctor("None"), Pat::unit_ctor("True")],
        ];

        let spec_some = specialize_matrix(&matrix, "Some", 1);
        assert_eq!(
            spec_some,
            vec![
                vec![Pat::unit_ctor("True"), Pat::Wild],
                vec![Pat::Wild, Pat::unit_ctor("False")],
            ]
        );

        let spec_none = specialize_matrix(&matrix, "None", 0);
        assert_eq!(
            spec_none,
            vec![vec![Pat::unit_ctor("False")], vec![Pat::unit_ctor("True")]]
        );

        let def = default_matrix(&matrix);
        assert_eq!(def, vec![vec![Pat::unit_ctor("False")]]);
    }

    #[test]
    fn flat_bool_exhaustive_and_non_exhaustive() {
        let sigs = standard_sigs();

        let ok = check_match_matrix(
            &sigs,
            "Bool",
            &[Pat::unit_ctor("True"), Pat::unit_ctor("False")],
        );
        assert!(ok.exhaustive);
        assert!(ok.redundant_arm_indices.is_empty());
        assert!(ok.diagnostics.is_empty());
        assert!(ok.is_clean());

        let missing = check_match_matrix(&sigs, "Bool", &[Pat::unit_ctor("True")]);
        assert!(!missing.exhaustive);
        assert_eq!(missing.missing_witness, Some(Pat::unit_ctor("False")));
        assert!(
            missing
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_PAT_NON_EXHAUSTIVE)
        );
    }

    #[test]
    fn nested_option_bool_detects_missing_deep_case() {
        let sigs = standard_sigs();

        let arms = vec![
            Pat::ctor("Some", vec![Pat::unit_ctor("True")]),
            Pat::unit_ctor("None"),
        ];
        let report = check_match_matrix(&sigs, "OptionBool", &arms);
        assert!(!report.exhaustive);
        assert_eq!(
            report.missing_witness,
            Some(Pat::ctor("Some", vec![Pat::unit_ctor("False")]))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_PAT_NON_EXHAUSTIVE)
        );

        // Direct 3-arg is_useful check matches
        let matrix: PatMatrix = arms.iter().map(|p| vec![p.clone()]).collect();
        assert!(is_useful(&sigs, &matrix, &[Pat::Wild]));
    }

    #[test]
    fn nested_pair_bool_diagonal_coverage_and_redundancy() {
        let sigs = standard_sigs();

        let arms = vec![
            Pat::ctor("Pair", vec![Pat::unit_ctor("True"), Pat::Wild]),
            Pat::ctor("Pair", vec![Pat::Wild, Pat::unit_ctor("False")]),
            Pat::ctor("Pair", vec![Pat::unit_ctor("False"), Pat::unit_ctor("True")]),
        ];
        let clean = check_match_matrix(&sigs, "PairBool", &arms);
        assert!(clean.exhaustive);
        assert!(clean.redundant_arm_indices.is_empty());
        assert!(clean.is_clean());

        // Adding Pair(False, False) as arm #3 must be flagged W-PAT-REDUNDANT
        let mut with_redundant = arms.clone();
        with_redundant.push(Pat::ctor(
            "Pair",
            vec![Pat::unit_ctor("False"), Pat::unit_ctor("False")],
        ));
        let report = check_match_matrix(&sigs, "PairBool", &with_redundant);
        assert!(report.exhaustive);
        assert_eq!(report.redundant_arm_indices, vec![3]);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == WARN_PAT_REDUNDANT && d.arm_index == Some(3))
        );

        // Dropping arm #2 makes Pair(False, True) uncovered
        let incomplete = check_match_matrix(&sigs, "PairBool", &arms[..2]);
        assert!(!incomplete.exhaustive);
        assert_eq!(
            incomplete.missing_witness,
            Some(Pat::ctor(
                "Pair",
                vec![Pat::unit_ctor("False"), Pat::unit_ctor("True")]
            ))
        );
    }

    #[test]
    fn deeply_nested_result_option_bool_exhaustive_and_redundant() {
        let sigs = standard_sigs();

        let arms = vec![
            Pat::ctor("Ok", vec![Pat::unit_ctor("None")]),
            Pat::ctor("Ok", vec![Pat::ctor("Some", vec![Pat::unit_ctor("True")])]),
            Pat::ctor("Ok", vec![Pat::ctor("Some", vec![Pat::unit_ctor("False")])]),
            Pat::ctor("Err", vec![Pat::Wild]),
            Pat::Wild, // redundant catch-all
        ];
        let report = check_match_matrix(&sigs, "ResultOptBool", &arms);
        assert!(report.exhaustive);
        assert_eq!(report.redundant_arm_indices, vec![4]);
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, WARN_PAT_REDUNDANT);
    }

    #[test]
    fn uninhabited_never_type_empty_match_is_exhaustive() {
        let sigs = standard_sigs();
        let report = check_match_matrix(&sigs, "Never", &[]);
        assert!(report.exhaustive);
        assert!(report.redundant_arm_indices.is_empty());
        assert!(report.missing_witness.is_none());
        assert!(report.is_clean());
    }
}
