// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Rémy-style Algebraic Effect Row Polymorphism, Effect Handler Elimination,
//! and Zero-Cost Static Evidence-Passing Lowering for Rust 2024.
//!
//! All collections use deterministic `BTreeMap`/`BTreeSet` (zero `HashMap`/`HashSet`),
//! pure `std` only, and zero dynamic dispatch (`dyn Trait`) or heap boxing in lowered
//! evidence signatures.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A Rémy-style algebraic effect row.
///
/// Supports both closed rows (e.g., pure `{}` or `{Db, Http}`) and open
/// row-polymorphic rows (e.g., `{Db, Http | E}`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct EffectRow {
    pub concrete: BTreeSet<String>,
    pub row_var: Option<String>,
}

impl EffectRow {
    /// Constructs a closed pure effect row `{}`.
    pub fn pure() -> Self {
        Self {
            concrete: BTreeSet::new(),
            row_var: None,
        }
    }

    /// Constructs a closed effect row with the given concrete effects.
    pub fn closed<I, S>(effects: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            concrete: effects.into_iter().map(Into::into).collect(),
            row_var: None,
        }
    }

    /// Constructs an open polymorphic effect row `{effects... | row_var}`.
    pub fn open<I, S, V>(effects: I, row_var: V) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
        V: Into<String>,
    {
        Self {
            concrete: effects.into_iter().map(Into::into).collect(),
            row_var: Some(row_var.into()),
        }
    }

    /// Returns `true` if the row is closed and contains no concrete effects (`{}`).
    pub fn is_pure(&self) -> bool {
        self.concrete.is_empty() && self.row_var.is_none()
    }

    /// Returns `true` if the row has an open row tail variable.
    pub fn is_open(&self) -> bool {
        self.row_var.is_some()
    }

    /// Returns `true` if the row is closed (no row tail variable).
    pub fn is_closed(&self) -> bool {
        self.row_var.is_none()
    }

    /// Returns `true` if `effect` is present in the concrete effect set.
    pub fn contains(&self, effect: &str) -> bool {
        self.concrete.contains(effect)
    }

    /// Returns a new row with `effect` inserted into its concrete set.
    pub fn extend(&self, effect: impl Into<String>) -> Self {
        let mut next = self.clone();
        next.concrete.insert(effect.into());
        next
    }

    /// Returns a new row with `effect` removed from its concrete set.
    pub fn without(&self, effect: &str) -> Self {
        let mut next = self.clone();
        next.concrete.remove(effect);
        next
    }

    /// Applies a row-variable substitution map transitively (with cycle protection).
    pub fn substitute(&self, subst: &BTreeMap<String, EffectRow>) -> Self {
        let mut result_concrete = self.concrete.clone();
        let mut current_var = self.row_var.clone();
        let mut visited = BTreeSet::new();

        while let Some(var_name) = current_var.clone() {
            if !visited.insert(var_name.clone()) {
                break;
            }
            if let Some(replacement) = subst.get(&var_name) {
                for eff in &replacement.concrete {
                    result_concrete.insert(eff.clone());
                }
                current_var = replacement.row_var.clone();
            } else {
                break;
            }
        }

        Self {
            concrete: result_concrete,
            row_var: current_var,
        }
    }
}

impl fmt::Display for EffectRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{")?;
        for (idx, eff) in self.concrete.iter().enumerate() {
            if idx > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{eff}")?;
        }
        if let Some(ref var_name) = self.row_var {
            if self.concrete.is_empty() {
                write!(f, "| {var_name}")?;
            } else {
                write!(f, " | {var_name}")?;
            }
        }
        write!(f, "}}")
    }
}

/// Specification of a lexically scoped algebraic effect handler that discharges
/// a single concrete effect via a statically typed Rust handler struct.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EffectHandlerSpec {
    pub handled_effect: String,
    pub handler_struct: String,
}

impl EffectHandlerSpec {
    /// Creates a new handler specification.
    pub fn new(handled_effect: impl Into<String>, handler_struct: impl Into<String>) -> Self {
        Self {
            handled_effect: handled_effect.into(),
            handler_struct: handler_struct.into(),
        }
    }
}

/// Errors produced during Rémy-style effect row unification and purity checking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowSolveError {
    /// An effect performed by the actual row is not permitted or handled by the expected row.
    UnhandledEffect(String),
    /// A pure closed row `{}` was expected, but an effectful row was supplied.
    PureViolation(String),
    /// Two effect rows cannot be unified (e.g., closed mismatch or same-variable occurs conflict).
    RowUnificationConflict(String),
}

impl fmt::Display for RowSolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnhandledEffect(msg) => write!(f, "unhandled effect: {msg}"),
            Self::PureViolation(msg) => write!(f, "pure violation: {msg}"),
            Self::RowUnificationConflict(msg) => write!(f, "row unification conflict: {msg}"),
        }
    }
}

impl std::error::Error for RowSolveError {}

/// Zero-cost static evidence-passing lowering result targeting Rust 2024 generics.
///
/// Concrete effects are lowered to monomorphized generic type parameters and
/// capability port references (`<E_Db: DbPort, E_Http: HttpPort>`), avoiding
/// `dyn Trait` vtables and heap allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceLowering {
    pub generic_params: Vec<String>,
    pub where_bounds: Vec<String>,
    pub evidence_args: Vec<String>,
    pub residual_row: EffectRow,
}

impl EvidenceLowering {
    /// Renders a zero-cost Rust 2024 function signature header incorporating
    /// the lowered static evidence parameters and arguments.
    pub fn render_rust_signature(
        &self,
        fn_name: &str,
        value_params: &str,
        return_type: &str,
    ) -> String {
        let generics = if self.generic_params.is_empty() {
            String::new()
        } else {
            format!("<{}>", self.generic_params.join(", "))
        };

        let mut all_args = self.evidence_args.clone();
        if !value_params.trim().is_empty() {
            all_args.push(value_params.trim().to_string());
        }

        let ret_suffix = if return_type.trim().is_empty() {
            String::new()
        } else {
            format!(" -> {}", return_type.trim())
        };

        format!(
            "pub fn {fn_name}{generics}({}){ret_suffix}",
            all_args.join(", ")
        )
    }
}

/// Unifies two Rémy-style effect rows (`expected` and `actual`), returning a
/// deterministic substitution mapping row variables to their unified `EffectRow`s.
pub fn unify_effect_rows(
    expected: &EffectRow,
    actual: &EffectRow,
) -> Result<BTreeMap<String, EffectRow>, RowSolveError> {
    let extra_in_actual: BTreeSet<String> = actual
        .concrete
        .difference(&expected.concrete)
        .cloned()
        .collect();
    let extra_in_expected: BTreeSet<String> = expected
        .concrete
        .difference(&actual.concrete)
        .cloned()
        .collect();

    let mut subst = BTreeMap::new();

    match (&expected.row_var, &actual.row_var) {
        // Closed vs. Closed
        (None, None) => {
            if expected.is_pure() && !actual.concrete.is_empty() {
                return Err(RowSolveError::PureViolation(format!(
                    "expected pure row {{}}, found {actual}"
                )));
            }
            if !extra_in_actual.is_empty() {
                return Err(RowSolveError::UnhandledEffect(format!(
                    "effects {} in actual row {actual} are not allowed by expected row {expected}",
                    join_effects(&extra_in_actual)
                )));
            }
            if !extra_in_expected.is_empty() {
                return Err(RowSolveError::RowUnificationConflict(format!(
                    "closed actual row {actual} is missing required effects {} from {expected}",
                    join_effects(&extra_in_expected)
                )));
            }
            Ok(subst)
        }

        // Open expected vs. Closed actual: {C_e | e_var} ~ {C_a}
        (Some(e_var), None) => {
            if !extra_in_expected.is_empty() {
                return Err(RowSolveError::RowUnificationConflict(format!(
                    "cannot unify open expected row {expected} with closed actual row {actual}: missing {}",
                    join_effects(&extra_in_expected)
                )));
            }
            subst.insert(
                e_var.clone(),
                EffectRow {
                    concrete: extra_in_actual,
                    row_var: None,
                },
            );
            Ok(subst)
        }

        // Closed expected vs. Open actual: {C_e} ~ {C_a | a_var}
        (None, Some(a_var)) => {
            if expected.is_pure() && !actual.concrete.is_empty() {
                return Err(RowSolveError::PureViolation(format!(
                    "expected pure row {{}}, found effectful open row {actual}"
                )));
            }
            if !extra_in_actual.is_empty() {
                return Err(RowSolveError::UnhandledEffect(format!(
                    "effects {} in open actual row {actual} are not allowed by closed expected row {expected}",
                    join_effects(&extra_in_actual)
                )));
            }
            subst.insert(
                a_var.clone(),
                EffectRow {
                    concrete: extra_in_expected,
                    row_var: None,
                },
            );
            Ok(subst)
        }

        // Open vs. Open: {C_e | e_var} ~ {C_a | a_var}
        (Some(e_var), Some(a_var)) => {
            if e_var == a_var {
                if extra_in_actual.is_empty() && extra_in_expected.is_empty() {
                    return Ok(subst);
                }
                return Err(RowSolveError::RowUnificationConflict(format!(
                    "occurs-check conflict unifying {expected} with {actual} sharing tail variable '{e_var}'"
                )));
            }

            if extra_in_expected.is_empty() && extra_in_actual.is_empty() {
                subst.insert(
                    e_var.clone(),
                    EffectRow {
                        concrete: BTreeSet::new(),
                        row_var: Some(a_var.clone()),
                    },
                );
            } else if extra_in_expected.is_empty() {
                subst.insert(
                    e_var.clone(),
                    EffectRow {
                        concrete: extra_in_actual,
                        row_var: Some(a_var.clone()),
                    },
                );
            } else if extra_in_actual.is_empty() {
                subst.insert(
                    a_var.clone(),
                    EffectRow {
                        concrete: extra_in_expected,
                        row_var: Some(e_var.clone()),
                    },
                );
            } else {
                let fresh_tail = format!("{e_var}_{a_var}_tail");
                subst.insert(
                    e_var.clone(),
                    EffectRow {
                        concrete: extra_in_actual,
                        row_var: Some(fresh_tail.clone()),
                    },
                );
                subst.insert(
                    a_var.clone(),
                    EffectRow {
                        concrete: extra_in_expected,
                        row_var: Some(fresh_tail),
                    },
                );
            }
            Ok(subst)
        }
    }
}

/// Discharges `handler.handled_effect` from `body_row`, preserving all remaining
/// concrete effects and any open row tail variable.
pub fn apply_handler(body_row: &EffectRow, handler: &EffectHandlerSpec) -> EffectRow {
    body_row.without(&handler.handled_effect)
}

/// Applies a sequence of effect handlers in order, discharging each handled effect.
pub fn apply_handlers(body_row: &EffectRow, handlers: &[EffectHandlerSpec]) -> EffectRow {
    handlers
        .iter()
        .fold(body_row.clone(), |acc, spec| apply_handler(&acc, spec))
}

/// Lowers an effect row into zero-cost Rust 2024 static evidence-passing parameters.
///
/// Each concrete effect `Eff` is lowered to:
///
///   generic parameter `E_<Eff>: <Eff>Port`
///
///   where bound `E_<Eff>: <Eff>Port`
///
///   evidence argument `ev_<eff>: &E_<Eff>`
///
/// Concrete effects are completely discharged into static generic parameters (zero
/// `dyn Trait`, zero heap boxing). Any open polymorphic tail variable remains in
/// `residual_row`.
pub fn lower_to_static_evidence(fn_name: &str, row: &EffectRow) -> EvidenceLowering {
    let _ = fn_name;

    let mut generic_params = Vec::with_capacity(row.concrete.len());
    let mut where_bounds = Vec::with_capacity(row.concrete.len());
    let mut evidence_args = Vec::with_capacity(row.concrete.len());

    for effect_name in &row.concrete {
        let pascal = sanitize_ident_pascal(effect_name);
        let snake = to_snake_case(effect_name);

        let type_param = format!("E_{pascal}");
        let port_trait = format!("{pascal}Port");
        let bound = format!("{type_param}: {port_trait}");

        generic_params.push(bound.clone());
        where_bounds.push(bound);
        evidence_args.push(format!("ev_{snake}: &{type_param}"));
    }

    let residual_row = EffectRow {
        concrete: BTreeSet::new(),
        row_var: row.row_var.clone(),
    };

    EvidenceLowering {
        generic_params,
        where_bounds,
        evidence_args,
        residual_row,
    }
}

fn join_effects(effects: &BTreeSet<String>) -> String {
    effects.iter().cloned().collect::<Vec<String>>().join(", ")
}

fn sanitize_ident_pascal(raw: &str) -> String {
    let mut out = String::new();
    for segment in raw.split(|c: char| !c.is_ascii_alphanumeric() || c == '_') {
        if segment.is_empty() {
            continue;
        }
        let mut chars = segment.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() {
        "Effect".to_string()
    } else {
        out
    }
}

fn to_snake_case(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_was_underscore = true;

    for ch in raw.chars() {
        if !ch.is_ascii_alphanumeric() || ch == '_' {
            if !prev_was_underscore && !out.is_empty() {
                out.push('_');
                prev_was_underscore = true;
            }
            continue;
        }
        if ch.is_ascii_uppercase() {
            if !prev_was_underscore && !out.is_empty() {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_was_underscore = false;
        } else {
            out.push(ch);
            prev_was_underscore = false;
        }
    }

    while out.ends_with('_') {
        out.pop();
    }

    if out.is_empty() {
        "effect".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_rows_unify_cleanly() {
        let expected = EffectRow::pure();
        let actual = EffectRow::pure();
        let subst = unify_effect_rows(&expected, &actual).expect("pure rows must unify");
        assert!(subst.is_empty());
        assert!(expected.is_pure());
        assert_eq!(expected.to_string(), "{}");
    }

    #[test]
    fn pure_violation_on_closed_effectful_row() {
        let expected = EffectRow::pure();
        let actual = EffectRow::closed(["Db"]);
        let err = unify_effect_rows(&expected, &actual).expect_err("must reject pure violation");
        assert!(matches!(err, RowSolveError::PureViolation(_)));
    }

    #[test]
    fn pure_violation_on_open_effectful_row() {
        let expected = EffectRow::pure();
        let actual = EffectRow::open(["Http"], "E");
        let err =
            unify_effect_rows(&expected, &actual).expect_err("must reject open pure violation");
        assert!(matches!(err, RowSolveError::PureViolation(_)));
    }

    #[test]
    fn closed_rows_unify_regardless_of_insertion_order() {
        let expected = EffectRow::closed(["Http", "Db"]);
        let actual = EffectRow::closed(["Db", "Http"]);
        let subst = unify_effect_rows(&expected, &actual).expect("identical sets must unify");
        assert!(subst.is_empty());
        assert_eq!(expected.to_string(), "{Db, Http}");
    }

    #[test]
    fn closed_rows_detect_unhandled_effect() {
        let expected = EffectRow::closed(["Db"]);
        let actual = EffectRow::closed(["Db", "Http"]);
        let err = unify_effect_rows(&expected, &actual).expect_err("must detect unhandled Http");
        assert!(matches!(err, RowSolveError::UnhandledEffect(msg) if msg.contains("Http")));
    }

    #[test]
    fn closed_rows_detect_missing_expected_effect() {
        let expected = EffectRow::closed(["Db", "Http"]);
        let actual = EffectRow::closed(["Db"]);
        let err = unify_effect_rows(&expected, &actual).expect_err("must detect closed conflict");
        assert!(matches!(err, RowSolveError::RowUnificationConflict(_)));
    }

    #[test]
    fn open_expected_unifies_with_closed_actual() {
        let expected = EffectRow::open(["Db"], "E");
        let actual = EffectRow::closed(["Db", "Http", "Log"]);
        let subst = unify_effect_rows(&expected, &actual).expect("open expected must unify");
        assert_eq!(subst.get("E"), Some(&EffectRow::closed(["Http", "Log"])));
        assert_eq!(expected.substitute(&subst), actual);
    }

    #[test]
    fn open_expected_rejects_closed_actual_missing_concrete_effect() {
        let expected = EffectRow::open(["Db", "Http"], "E");
        let actual = EffectRow::closed(["Db"]);
        let err = unify_effect_rows(&expected, &actual).expect_err("must reject missing Http");
        assert!(matches!(err, RowSolveError::RowUnificationConflict(_)));
    }

    #[test]
    fn closed_expected_unifies_with_open_actual() {
        let expected = EffectRow::closed(["Db", "Http"]);
        let actual = EffectRow::open(["Db"], "R");
        let subst = unify_effect_rows(&expected, &actual).expect("closed expected must unify");
        assert_eq!(subst.get("R"), Some(&EffectRow::closed(["Http"])));
        assert_eq!(actual.substitute(&subst), expected);
    }

    #[test]
    fn closed_pure_unifies_with_empty_open_row() {
        let expected = EffectRow::pure();
        let actual = EffectRow::open(Vec::<String>::new(), "R");
        let subst = unify_effect_rows(&expected, &actual).expect("polymorphic pure must unify");
        assert_eq!(subst.get("R"), Some(&EffectRow::pure()));
        assert_eq!(actual.substitute(&subst), EffectRow::pure());
    }

    #[test]
    fn closed_expected_rejects_unhandled_effect_in_open_actual() {
        let expected = EffectRow::closed(["Db"]);
        let actual = EffectRow::open(["Http"], "R");
        let err = unify_effect_rows(&expected, &actual).expect_err("must reject unhandled Http");
        assert!(matches!(err, RowSolveError::UnhandledEffect(msg) if msg.contains("Http")));
    }

    #[test]
    fn open_rows_with_distinct_vars_and_disjoint_effects_unify_via_fresh_tail() {
        let expected = EffectRow::open(["Db"], "E");
        let actual = EffectRow::open(["Http"], "R");
        let subst = unify_effect_rows(&expected, &actual).expect("distinct open rows must unify");
        let unified_expected = expected.substitute(&subst);
        let unified_actual = actual.substitute(&subst);
        assert_eq!(unified_expected, unified_actual);
        assert!(unified_expected.contains("Db"));
        assert!(unified_expected.contains("Http"));
        assert_eq!(unified_expected.row_var.as_deref(), Some("E_R_tail"));
    }

    #[test]
    fn open_rows_with_subset_effects_alias_cleanly() {
        let expected = EffectRow::open(["Db"], "E");
        let actual = EffectRow::open(["Db", "Http"], "R");
        let subst = unify_effect_rows(&expected, &actual).expect("subset open rows must unify");
        assert_eq!(subst.get("E"), Some(&EffectRow::open(["Http"], "R")));
        assert_eq!(expected.substitute(&subst), actual.substitute(&subst));
    }

    #[test]
    fn open_rows_with_same_var_and_identical_effects_unify() {
        let expected = EffectRow::open(["Db"], "E");
        let actual = EffectRow::open(["Db"], "E");
        let subst = unify_effect_rows(&expected, &actual).expect("identical open rows must unify");
        assert!(subst.is_empty());
    }

    #[test]
    fn open_rows_with_same_var_and_different_effects_fail_occurs_check() {
        let expected = EffectRow::open(["Db"], "E");
        let actual = EffectRow::open(["Http"], "E");
        let err = unify_effect_rows(&expected, &actual).expect_err("same-var conflict must fail");
        assert!(matches!(err, RowSolveError::RowUnificationConflict(_)));
    }

    #[test]
    fn handler_elimination_discharges_target_effect() {
        let body = EffectRow::open(["Db", "Http"], "E");
        let db_handler = EffectHandlerSpec::new("Db", "PostgresDbHandler");
        let after_db = apply_handler(&body, &db_handler);

        assert!(!after_db.contains("Db"));
        assert!(after_db.contains("Http"));
        assert_eq!(after_db.row_var.as_deref(), Some("E"));
        assert_eq!(after_db.to_string(), "{Http | E}");
    }

    #[test]
    fn chained_handlers_discharge_closed_row_to_pure() {
        let body = EffectRow::closed(["Db", "Http"]);
        let handlers = [
            EffectHandlerSpec::new("Db", "SqliteDbHandler"),
            EffectHandlerSpec::new("Http", "MockHttpHandler"),
        ];
        let residual = apply_handlers(&body, &handlers);
        assert!(residual.is_pure());
        assert!(unify_effect_rows(&EffectRow::pure(), &residual).is_ok());
    }

    #[test]
    fn static_evidence_lowering_emits_zero_cost_generics() {
        let row = EffectRow::closed(["Http", "Db"]);
        let lowered = lower_to_static_evidence("transfer_funds", &row);

        assert_eq!(
            lowered.generic_params,
            vec!["E_Db: DbPort".to_string(), "E_Http: HttpPort".to_string()]
        );
        assert_eq!(
            lowered.where_bounds,
            vec!["E_Db: DbPort".to_string(), "E_Http: HttpPort".to_string()]
        );
        assert_eq!(
            lowered.evidence_args,
            vec!["ev_db: &E_Db".to_string(), "ev_http: &E_Http".to_string()]
        );
        assert!(lowered.residual_row.is_pure());

        let sig = lowered.render_rust_signature("transfer_funds", "amount: u64", "Result<(), Err>");
        assert_eq!(
            sig,
            "pub fn transfer_funds<E_Db: DbPort, E_Http: HttpPort>(ev_db: &E_Db, ev_http: &E_Http, amount: u64) -> Result<(), Err>"
        );
        assert!(!sig.contains("dyn "));
        assert!(!sig.contains("Box<"));
    }

    #[test]
    fn static_evidence_lowering_preserves_open_residual_row() {
        let row = EffectRow::open(["Db", "FileIo"], "E");
        let lowered = lower_to_static_evidence("sync_ledger", &row);

        assert_eq!(
            lowered.generic_params,
            vec![
                "E_Db: DbPort".to_string(),
                "E_FileIo: FileIoPort".to_string()
            ]
        );
        assert_eq!(
            lowered.evidence_args,
            vec![
                "ev_db: &E_Db".to_string(),
                "ev_file_io: &E_FileIo".to_string()
            ]
        );
        assert_eq!(
            lowered.residual_row,
            EffectRow::open(Vec::<String>::new(), "E")
        );
        assert_eq!(lowered.residual_row.to_string(), "{| E}");
    }

    #[test]
    fn static_evidence_lowering_for_pure_row_has_zero_overhead() {
        let lowered = lower_to_static_evidence("compute_hash", &EffectRow::pure());
        assert!(lowered.generic_params.is_empty());
        assert!(lowered.where_bounds.is_empty());
        assert!(lowered.evidence_args.is_empty());
        assert!(lowered.residual_row.is_pure());
        assert_eq!(
            lowered.render_rust_signature("compute_hash", "x: u64", "u64"),
            "pub fn compute_hash(x: u64) -> u64"
        );
    }
}
