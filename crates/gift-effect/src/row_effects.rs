//! Row-polymorphic first-order algebraic effect rows, handler discharge (`with A + B`),
//! covariant subeffect checking, and CPS boundary enforcement (`E-EFF-CPS-IN-NONCPS`).
//!
//! Grounded in `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §2.1, §2.2, §5.2.
//! Zero external crates; `#![forbid(unsafe_code)]`.

use std::collections::BTreeSet;
use std::fmt;

use gift_ir::diag::DiagCode;

/// Diagnostic code emitted when a suspending/CPS effect is invoked inside a
/// non-CPS synchronous, Zone-A, or `Secret<T>::expose_scoped` context.
pub const E_EFF_CPS_IN_NONCPS: &str = "E-EFF-CPS-IN-NONCPS";

/// Built-in effect names classified as suspending / CPS-requiring effects.
const BUILTIN_CPS_EFFECTS: &[&str] = &[
    "Suspend",
    "Yield",
    "Async",
    "Await",
    "Persist",
    "PersistedCps",
    "IoFlight",
    "Sleep",
    "Wait",
    "Recv",
    "SendAsync",
    "Checkpoint",
];

/// Execution context governing whether suspending/CPS effects are permitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionContext {
    /// Strict total/synchronous Zone-A execution (no CPS suspension allowed).
    ZoneA,
    /// Non-CPS synchronous context (e.g., `Tier L-Strict`, `Tier L-Iso`, or FFI callback).
    NonCpsSync,
    /// Rank-2 `Secret<T>::expose_scoped` closure body (`!CPS`, Gate 3).
    SecretExposeScoped,
    /// Zone B/C context where CPS suspension and persisted continuations are allowed.
    CpsAllowed,
}

impl ExecutionContext {
    /// Returns `true` iff CPS / suspending effects are permitted in this context.
    #[must_use]
    pub const fn allows_cps(self) -> bool {
        matches!(self, Self::CpsAllowed)
    }
}

/// Errors produced by effect-row composition, handler discharge, subeffecting,
/// or CPS boundary validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectRowError {
    /// Attempted to compose two open rows carrying distinct row tail variables.
    ConflictingRowTails { lhs: String, rhs: String },
    /// Subeffect check failed because `actual` requires concrete effects absent from `allowed`.
    UnhandledEffects { missing: BTreeSet<String> },
    /// Subeffect check failed because row tail variables are incompatible.
    RowTailMismatch {
        actual_tail: Option<String>,
        allowed_tail: Option<String>,
    },
    /// Suspending/CPS effect (or unclosed polymorphic tail) crossed a non-CPS boundary.
    CpsInNonCps {
        code: &'static str,
        context: ExecutionContext,
        offending_effects: BTreeSet<String>,
        open_tail: Option<String>,
    },
}

impl EffectRowError {
    /// Returns the canonical `gift-ir` [`DiagCode`] corresponding to this error.
    #[must_use]
    pub const fn diag_code(&self) -> DiagCode {
        match self {
            Self::CpsInNonCps {
                context: ExecutionContext::SecretExposeScoped,
                ..
            } => DiagCode::ESecExposeCps,
            Self::CpsInNonCps { .. }
            | Self::ConflictingRowTails { .. }
            | Self::UnhandledEffects { .. }
            | Self::RowTailMismatch { .. } => DiagCode::EEffLinearMultishot,
        }
    }
}

impl fmt::Display for EffectRowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConflictingRowTails { lhs, rhs } => {
                write!(f, "cannot compose effect rows with distinct tails `{lhs}` and `{rhs}`")
            }
            Self::UnhandledEffects { missing } => {
                let list: Vec<&str> = missing.iter().map(String::as_str).collect();
                write!(f, "unhandled effects in subeffect check: {}", list.join(", "))
            }
            Self::RowTailMismatch {
                actual_tail,
                allowed_tail,
            } => write!(
                f,
                "effect row tail mismatch: actual={actual_tail:?}, allowed={allowed_tail:?}"
            ),
            Self::CpsInNonCps {
                code,
                context,
                offending_effects,
                open_tail,
            } => {
                let list: Vec<&str> = offending_effects.iter().map(String::as_str).collect();
                write!(
                    f,
                    "[{code}] suspending/CPS effect forbidden in {context:?} context (effects=[{}], open_tail={open_tail:?})",
                    list.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for EffectRowError {}

/// Row-polymorphic effect row (`by PortA, PortB | tail`).
///
/// Uses a canonical `BTreeSet<String>` for deterministic ordering and equality,
/// paired with an optional row-polymorphic tail variable.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct EffectRow {
    /// Concrete effects present in this row.
    pub effects: BTreeSet<String>,
    /// Optional row-polymorphic tail variable (e.g., `Some("e")`); `None` denotes a closed row.
    pub tail: Option<String>,
}

impl EffectRow {
    /// Creates an empty closed (pure) effect row.
    #[must_use]
    pub const fn pure() -> Self {
        Self {
            effects: BTreeSet::new(),
            tail: None,
        }
    }

    /// Creates a closed effect row from an iterator of effect names.
    #[must_use]
    pub fn closed<I, S>(effects: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            effects: effects.into_iter().map(Into::into).collect(),
            tail: None,
        }
    }

    /// Creates an open polymorphic effect row with the given concrete effects and tail variable.
    #[must_use]
    pub fn open<I, S>(effects: I, tail: impl Into<String>) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            effects: effects.into_iter().map(Into::into).collect(),
            tail: Some(tail.into()),
        }
    }

    /// Returns `true` iff the row is closed and contains no concrete effects.
    #[must_use]
    pub fn is_pure(&self) -> bool {
        self.effects.is_empty() && self.tail.is_none()
    }

    /// Returns `true` iff the row has no polymorphic tail variable.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.tail.is_none()
    }

    /// Returns `true` iff the row contains an open polymorphic tail variable.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.tail.is_some()
    }

    /// Returns `true` iff `effect` is explicitly present in this row.
    #[must_use]
    pub fn contains(&self, effect: &str) -> bool {
        self.effects.contains(effect)
    }

    /// Inserts a concrete effect into this row.
    pub fn insert(&mut self, effect: impl Into<String>) {
        self.effects.insert(effect.into());
    }

    /// Composes two effect rows (`self ∪ other`).
    ///
    /// Succeeds if at most one distinct row tail variable appears across both rows;
    /// fails closed with [`EffectRowError::ConflictingRowTails`] otherwise.
    pub fn union(&self, other: &Self) -> Result<Self, EffectRowError> {
        let tail = match (&self.tail, &other.tail) {
            (None, None) => None,
            (Some(t), None) | (None, Some(t)) => Some(t.clone()),
            (Some(lhs), Some(rhs)) if lhs == rhs => Some(lhs.clone()),
            (Some(lhs), Some(rhs)) => {
                return Err(EffectRowError::ConflictingRowTails {
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
            }
        };
        let mut effects = self.effects.clone();
        effects.extend(other.effects.iter().cloned());
        Ok(Self { effects, tail })
    }

    /// Instantiates row tail variable `var` with `replacement`, preserving all concrete effects.
    #[must_use]
    pub fn substitute_tail(&self, var: &str, replacement: &Self) -> Self {
        if self.tail.as_deref() != Some(var) {
            return self.clone();
        }
        let mut effects = self.effects.clone();
        effects.extend(replacement.effects.iter().cloned());
        Self {
            effects,
            tail: replacement.tail.clone(),
        }
    }
}

/// Composable effect handler descriptor (`with A + B`).
///
/// Discharges `handled` effects from an enclosed computation while optionally
/// introducing `introduced` effects required by the handler's own implementation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EffectHandler {
    /// Concrete effects discharged by this handler.
    pub handled: BTreeSet<String>,
    /// Residual effects introduced by executing the handler itself.
    pub introduced: EffectRow,
}

impl EffectHandler {
    /// Creates a pure handler discharging a single effect or set of effects (`with A + B`).
    #[must_use]
    pub fn discharging<I, S>(effects: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            handled: effects.into_iter().map(Into::into).collect(),
            introduced: EffectRow::pure(),
        }
    }

    /// Attaches residual effects introduced by the handler implementation itself.
    #[must_use]
    pub fn with_introduced(mut self, introduced: EffectRow) -> Self {
        self.introduced = introduced;
        self
    }

    /// Composes two handlers (`with A` + `with B` -> `with A + B`).
    pub fn compose(&self, other: &Self) -> Result<Self, EffectRowError> {
        let mut handled = self.handled.clone();
        handled.extend(other.handled.iter().cloned());
        let introduced = self.introduced.union(&other.introduced)?;
        Ok(Self {
            handled,
            introduced,
        })
    }
}

/// Discharges all effects handled by `handler` (`with A + B`) from `body`, then
/// composes any residual effects introduced by the handler itself.
pub fn discharge_handler(
    body: &EffectRow,
    handler: &EffectHandler,
) -> Result<EffectRow, EffectRowError> {
    let remaining_effects: BTreeSet<String> = body
        .effects
        .difference(&handler.handled)
        .cloned()
        .collect();
    let remaining = EffectRow {
        effects: remaining_effects,
        tail: body.tail.clone(),
    };
    remaining.union(&handler.introduced)
}

/// Checks covariant subeffecting `actual ⊑ allowed` (`spec/02` §2.2).
///
/// - Every concrete effect in `actual` MUST appear in `allowed.effects`.
/// - If `actual` is closed (`tail == None`), any `allowed.tail` is accepted (`∅ ⊑ r`).
/// - If `actual` is open (`tail == Some(t)`), `allowed` MUST carry the exact same tail `Some(t)`.
pub fn subeffect_check(actual: &EffectRow, allowed: &EffectRow) -> Result<(), EffectRowError> {
    let missing: BTreeSet<String> = actual
        .effects
        .difference(&allowed.effects)
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(EffectRowError::UnhandledEffects { missing });
    }

    match (&actual.tail, &allowed.tail) {
        (None, _) => Ok(()),
        (Some(a), Some(b)) if a == b => Ok(()),
        (actual_tail, allowed_tail) => Err(EffectRowError::RowTailMismatch {
            actual_tail: actual_tail.clone(),
            allowed_tail: allowed_tail.clone(),
        }),
    }
}

/// Returns `true` iff `effect_name` is a built-in suspending/CPS effect.
#[must_use]
pub fn is_cps_effect(effect_name: &str) -> bool {
    BUILTIN_CPS_EFFECTS.contains(&effect_name)
        || effect_name.starts_with("Cps.")
        || effect_name.starts_with("Async.")
}

/// Enforces the CPS execution boundary, rejecting `E-EFF-CPS-IN-NONCPS` whenever
/// a suspending/CPS effect (or unclosed polymorphic tail) is invoked inside a
/// non-CPS synchronous, Zone-A, or `Secret<T>::expose_scoped` context.
pub fn check_cps_boundary(
    row: &EffectRow,
    context: ExecutionContext,
) -> Result<(), EffectRowError> {
    check_cps_boundary_with_custom(row, context, &BTreeSet::new())
}

/// Variant of [`check_cps_boundary`] that additionally treats `extra_cps_effects`
/// as suspending/CPS effects.
pub fn check_cps_boundary_with_custom(
    row: &EffectRow,
    context: ExecutionContext,
    extra_cps_effects: &BTreeSet<String>,
) -> Result<(), EffectRowError> {
    if context.allows_cps() {
        return Ok(());
    }

    let offending_effects: BTreeSet<String> = row
        .effects
        .iter()
        .filter(|e| is_cps_effect(e.as_str()) || extra_cps_effects.contains(e.as_str()))
        .cloned()
        .collect();

    if !offending_effects.is_empty() || row.tail.is_some() {
        return Err(EffectRowError::CpsInNonCps {
            code: E_EFF_CPS_IN_NONCPS,
            context,
            offending_effects,
            open_tail: row.tail.clone(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handler_discharge_with_composed_handlers() {
        let body = EffectRow::open(["Db", "Clock", "Net", "Log"], "r");
        let h_db = EffectHandler::discharging(["Db"]);
        let h_net_clock = EffectHandler::discharging(["Net", "Clock"])
            .with_introduced(EffectRow::closed(["Metrics"]));

        // Compose `with Db + (Net, Clock)`
        let combined = h_db.compose(&h_net_clock).expect("compose handlers");
        let after = discharge_handler(&body, &combined).expect("discharge");

        assert_eq!(after, EffectRow::open(["Log", "Metrics"], "r"));
        assert!(!after.contains("Db"));
        assert!(!after.contains("Net"));
        assert!(!after.contains("Clock"));
        assert!(after.contains("Log"));
        assert!(after.contains("Metrics"));
    }

    #[test]
    fn row_composition_and_tail_substitution() {
        let r1 = EffectRow::open(["Db"], "e");
        let r2 = EffectRow::closed(["Log"]);
        let composed = r1.union(&r2).expect("open + closed");
        assert_eq!(composed, EffectRow::open(["Db", "Log"], "e"));

        // Same tail composes cleanly.
        let r3 = EffectRow::open(["Clock"], "e");
        let composed_same = r1.union(&r3).expect("same tail");
        assert_eq!(composed_same, EffectRow::open(["Db", "Clock"], "e"));

        // Distinct tails fail closed.
        let r_other = EffectRow::open(["Net"], "f");
        assert_eq!(
            r1.union(&r_other),
            Err(EffectRowError::ConflictingRowTails {
                lhs: "e".to_owned(),
                rhs: "f".to_owned(),
            })
        );

        // Substituting tail variable closes or re-opens row cleanly.
        let instantiated = composed.substitute_tail("e", &EffectRow::closed(["Metrics"]));
        assert!(instantiated.is_closed());
        assert_eq!(instantiated, EffectRow::closed(["Db", "Log", "Metrics"]));
    }

    #[test]
    fn subeffect_check_closed_and_open_rows() {
        let pure = EffectRow::pure();
        let db = EffectRow::closed(["Db"]);
        let db_log = EffectRow::closed(["Db", "Log"]);
        let db_open_e = EffectRow::open(["Db"], "e");
        let db_log_open_e = EffectRow::open(["Db", "Log"], "e");
        let db_open_f = EffectRow::open(["Db"], "f");

        assert!(subeffect_check(&pure, &db_log).is_ok());
        assert!(subeffect_check(&db, &db_log).is_ok());
        assert!(subeffect_check(&db, &db_open_e).is_ok());
        assert!(subeffect_check(&db_open_e, &db_log_open_e).is_ok());

        // Missing concrete effect rejected.
        assert_eq!(
            subeffect_check(&db_log, &db),
            Err(EffectRowError::UnhandledEffects {
                missing: BTreeSet::from(["Log".to_owned()]),
            })
        );

        // Open row cannot subeffect a closed row.
        assert_eq!(
            subeffect_check(&db_open_e, &db_log),
            Err(EffectRowError::RowTailMismatch {
                actual_tail: Some("e".to_owned()),
                allowed_tail: None,
            })
        );

        // Distinct tail variables rejected.
        assert_eq!(
            subeffect_check(&db_open_e, &db_open_f),
            Err(EffectRowError::RowTailMismatch {
                actual_tail: Some("e".to_owned()),
                allowed_tail: Some("f".to_owned()),
            })
        );
    }

    #[test]
    fn cps_boundary_rejects_e_eff_cps_in_noncps() {
        let sync_row = EffectRow::closed(["State", "Log"]);
        let cps_row = EffectRow::closed(["State", "Suspend", "IoFlight"]);
        let open_row = EffectRow::open(["State"], "e");

        // Non-CPS synchronous effects pass in ZoneA / NonCpsSync / SecretExposeScoped.
        assert!(check_cps_boundary(&sync_row, ExecutionContext::ZoneA).is_ok());
        assert!(check_cps_boundary(&sync_row, ExecutionContext::NonCpsSync).is_ok());
        assert!(check_cps_boundary(&sync_row, ExecutionContext::SecretExposeScoped).is_ok());

        // CPS effects allowed in CpsAllowed.
        assert!(check_cps_boundary(&cps_row, ExecutionContext::CpsAllowed).is_ok());
        assert!(check_cps_boundary(&open_row, ExecutionContext::CpsAllowed).is_ok());

        // CPS effects rejected in ZoneA with E-EFF-CPS-IN-NONCPS.
        let err_za = check_cps_boundary(&cps_row, ExecutionContext::ZoneA).unwrap_err();
        assert_eq!(
            err_za,
            EffectRowError::CpsInNonCps {
                code: E_EFF_CPS_IN_NONCPS,
                context: ExecutionContext::ZoneA,
                offending_effects: BTreeSet::from(["IoFlight".to_owned(), "Suspend".to_owned()]),
                open_tail: None,
            }
        );

        // CPS effects rejected in NonCpsSync and SecretExposeScoped.
        let err_sync = check_cps_boundary(&cps_row, ExecutionContext::NonCpsSync).unwrap_err();
        assert!(matches!(
            err_sync,
            EffectRowError::CpsInNonCps {
                code: E_EFF_CPS_IN_NONCPS,
                context: ExecutionContext::NonCpsSync,
                ..
            }
        ));

        let err_sec =
            check_cps_boundary(&cps_row, ExecutionContext::SecretExposeScoped).unwrap_err();
        assert_eq!(err_sec.diag_code(), DiagCode::ESecExposeCps);

        // Open polymorphic tail rejected fail-closed in ZoneA.
        let err_open = check_cps_boundary(&open_row, ExecutionContext::ZoneA).unwrap_err();
        assert_eq!(
            err_open,
            EffectRowError::CpsInNonCps {
                code: E_EFF_CPS_IN_NONCPS,
                context: ExecutionContext::ZoneA,
                offending_effects: BTreeSet::new(),
                open_tail: Some("e".to_owned()),
            }
        );

        // Custom CPS effect registration rejected in NonCpsSync.
        let custom_row = EffectRow::closed(["DbTxnSuspend"]);
        let custom_set = BTreeSet::from(["DbTxnSuspend".to_owned()]);
        assert!(check_cps_boundary_with_custom(
            &custom_row,
            ExecutionContext::NonCpsSync,
            &custom_set
        )
        .is_err());
    }
}
