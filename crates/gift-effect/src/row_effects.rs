//! Row-polymorphic first-order algebraic effect rows, handler discharge (`with A + B`),
//! covariant subeffect checking, and CPS boundary enforcement (`E-EFF-CPS-IN-NONCPS`).
//! Grounded in `spec/02` §2.1, §2.2, §5.2. Zero external crates; `#![forbid(unsafe_code)]`.

use std::collections::BTreeSet;
use std::fmt;

use gift_ir::diag::DiagCode;

pub const E_EFF_CPS_IN_NONCPS: &str = "E-EFF-CPS-IN-NONCPS";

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

fn collect_set<I: IntoIterator<Item = S>, S: Into<String>>(items: I) -> BTreeSet<String> {
    items.into_iter().map(Into::into).collect()
}

fn diff_set(lhs: &BTreeSet<String>, rhs: &BTreeSet<String>) -> BTreeSet<String> {
    lhs.difference(rhs).cloned().collect()
}

fn join_set(set: &BTreeSet<String>) -> String {
    set.iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Execution context governing whether suspending/CPS effects are permitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExecutionContext {
    ZoneA,
    NonCpsSync,
    SecretExposeScoped,
    CpsAllowed,
}

impl ExecutionContext {
    #[must_use]
    pub const fn allows_cps(self) -> bool {
        matches!(self, Self::CpsAllowed)
    }
}

/// Errors produced by effect-row composition, handler discharge, subeffecting, or CPS validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectRowError {
    ConflictingRowTails {
        lhs: String,
        rhs: String,
    },
    UnhandledEffects {
        missing: BTreeSet<String>,
    },
    RowTailMismatch {
        actual_tail: Option<String>,
        allowed_tail: Option<String>,
    },
    CpsInNonCps {
        code: &'static str,
        context: ExecutionContext,
        offending_effects: BTreeSet<String>,
        open_tail: Option<String>,
    },
}

impl EffectRowError {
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
                write!(
                    f,
                    "cannot compose effect rows with distinct tails `{lhs}` and `{rhs}`"
                )
            }
            Self::UnhandledEffects { missing } => {
                write!(
                    f,
                    "unhandled effects in subeffect check: {}",
                    join_set(missing)
                )
            }
            Self::RowTailMismatch {
                actual_tail,
                allowed_tail,
            } => {
                write!(
                    f,
                    "effect row tail mismatch: actual={actual_tail:?}, allowed={allowed_tail:?}"
                )
            }
            Self::CpsInNonCps {
                code,
                context,
                offending_effects,
                open_tail,
            } => write!(
                f,
                "[{code}] suspending/CPS effect forbidden in {context:?} context (effects=[{}], open_tail={open_tail:?})",
                join_set(offending_effects)
            ),
        }
    }
}

impl std::error::Error for EffectRowError {}

/// Row-polymorphic effect row (`by PortA, PortB | tail`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct EffectRow {
    pub effects: BTreeSet<String>,
    pub tail: Option<String>,
}

impl EffectRow {
    #[must_use]
    pub const fn pure() -> Self {
        Self {
            effects: BTreeSet::new(),
            tail: None,
        }
    }
    #[must_use]
    pub fn closed<I: IntoIterator<Item = S>, S: Into<String>>(effects: I) -> Self {
        Self {
            effects: collect_set(effects),
            tail: None,
        }
    }
    #[must_use]
    pub fn open<I: IntoIterator<Item = S>, S: Into<String>>(
        effects: I,
        tail: impl Into<String>,
    ) -> Self {
        Self {
            effects: collect_set(effects),
            tail: Some(tail.into()),
        }
    }
    #[must_use]
    pub fn is_pure(&self) -> bool {
        self.effects.is_empty() && self.tail.is_none()
    }
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.tail.is_none()
    }
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.tail.is_some()
    }
    #[must_use]
    pub fn contains(&self, effect: &str) -> bool {
        self.effects.contains(effect)
    }
    pub fn insert(&mut self, effect: impl Into<String>) {
        self.effects.insert(effect.into());
    }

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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EffectHandler {
    pub handled: BTreeSet<String>,
    pub introduced: EffectRow,
}

impl EffectHandler {
    #[must_use]
    pub fn discharging<I: IntoIterator<Item = S>, S: Into<String>>(effects: I) -> Self {
        Self {
            handled: collect_set(effects),
            introduced: EffectRow::pure(),
        }
    }
    #[must_use]
    pub fn with_introduced(mut self, introduced: EffectRow) -> Self {
        self.introduced = introduced;
        self
    }
    pub fn compose(&self, other: &Self) -> Result<Self, EffectRowError> {
        let mut handled = self.handled.clone();
        handled.extend(other.handled.iter().cloned());
        Ok(Self {
            handled,
            introduced: self.introduced.union(&other.introduced)?,
        })
    }
}

/// Discharges effects handled by `handler` from `body`, then composes `handler.introduced`.
pub fn discharge_handler(
    body: &EffectRow,
    handler: &EffectHandler,
) -> Result<EffectRow, EffectRowError> {
    EffectRow {
        effects: diff_set(&body.effects, &handler.handled),
        tail: body.tail.clone(),
    }
    .union(&handler.introduced)
}

/// Checks covariant subeffecting `actual ⊑ allowed` (`spec/02` §2.2).
pub fn subeffect_check(actual: &EffectRow, allowed: &EffectRow) -> Result<(), EffectRowError> {
    let missing = diff_set(&actual.effects, &allowed.effects);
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

/// Enforces the CPS boundary, rejecting `E-EFF-CPS-IN-NONCPS` in non-CPS contexts.
pub fn check_cps_boundary(
    row: &EffectRow,
    context: ExecutionContext,
) -> Result<(), EffectRowError> {
    check_cps_boundary_with_custom(row, context, &BTreeSet::new())
}

/// Variant of [`check_cps_boundary`] additionally treating `extra_cps_effects` as CPS.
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
        let combined = EffectHandler::discharging(["Db"])
            .compose(
                &EffectHandler::discharging(["Net", "Clock"])
                    .with_introduced(EffectRow::closed(["Metrics"])),
            )
            .expect("compose handlers");
        let after = discharge_handler(&body, &combined).expect("discharge");
        assert_eq!(after, EffectRow::open(["Log", "Metrics"], "r"));
        for removed in ["Db", "Net", "Clock"] {
            assert!(!after.contains(removed));
        }
        for kept in ["Log", "Metrics"] {
            assert!(after.contains(kept));
        }
    }

    #[test]
    fn row_composition_and_tail_substitution() {
        let r1 = EffectRow::open(["Db"], "e");
        let composed = r1
            .union(&EffectRow::closed(["Log"]))
            .expect("open + closed");
        assert_eq!(composed, EffectRow::open(["Db", "Log"], "e"));
        assert_eq!(
            r1.union(&EffectRow::open(["Clock"], "e"))
                .expect("same tail"),
            EffectRow::open(["Db", "Clock"], "e")
        );
        assert_eq!(
            r1.union(&EffectRow::open(["Net"], "f")),
            Err(EffectRowError::ConflictingRowTails {
                lhs: "e".to_owned(),
                rhs: "f".to_owned()
            })
        );
        let instantiated = composed.substitute_tail("e", &EffectRow::closed(["Metrics"]));
        assert!(instantiated.is_closed());
        assert_eq!(instantiated, EffectRow::closed(["Db", "Log", "Metrics"]));
    }

    #[test]
    fn subeffect_check_closed_and_open_rows() {
        let (pure, db, db_log) = (
            EffectRow::pure(),
            EffectRow::closed(["Db"]),
            EffectRow::closed(["Db", "Log"]),
        );
        let (db_e, db_log_e, db_f) = (
            EffectRow::open(["Db"], "e"),
            EffectRow::open(["Db", "Log"], "e"),
            EffectRow::open(["Db"], "f"),
        );
        for (a, b) in [
            (&pure, &db_log),
            (&db, &db_log),
            (&db, &db_e),
            (&db_e, &db_log_e),
        ] {
            assert!(subeffect_check(a, b).is_ok());
        }
        assert_eq!(
            subeffect_check(&db_log, &db),
            Err(EffectRowError::UnhandledEffects {
                missing: BTreeSet::from(["Log".to_owned()])
            })
        );
        assert_eq!(
            subeffect_check(&db_e, &db_log),
            Err(EffectRowError::RowTailMismatch {
                actual_tail: Some("e".to_owned()),
                allowed_tail: None
            })
        );
        assert_eq!(
            subeffect_check(&db_e, &db_f),
            Err(EffectRowError::RowTailMismatch {
                actual_tail: Some("e".to_owned()),
                allowed_tail: Some("f".to_owned())
            })
        );
    }

    #[test]
    fn cps_boundary_rejects_e_eff_cps_in_noncps() {
        let sync_row = EffectRow::closed(["State", "Log"]);
        let cps_row = EffectRow::closed(["State", "Suspend", "IoFlight"]);
        let open_row = EffectRow::open(["State"], "e");

        for ctx in [
            ExecutionContext::ZoneA,
            ExecutionContext::NonCpsSync,
            ExecutionContext::SecretExposeScoped,
        ] {
            assert!(check_cps_boundary(&sync_row, ctx).is_ok());
        }
        for row in [&cps_row, &open_row] {
            assert!(check_cps_boundary(row, ExecutionContext::CpsAllowed).is_ok());
        }
        assert_eq!(
            check_cps_boundary(&cps_row, ExecutionContext::ZoneA).unwrap_err(),
            EffectRowError::CpsInNonCps {
                code: E_EFF_CPS_IN_NONCPS,
                context: ExecutionContext::ZoneA,
                offending_effects: BTreeSet::from(["IoFlight".to_owned(), "Suspend".to_owned()]),
                open_tail: None,
            }
        );
        assert!(matches!(
            check_cps_boundary(&cps_row, ExecutionContext::NonCpsSync).unwrap_err(),
            EffectRowError::CpsInNonCps {
                code: E_EFF_CPS_IN_NONCPS,
                context: ExecutionContext::NonCpsSync,
                ..
            }
        ));
        assert_eq!(
            check_cps_boundary(&cps_row, ExecutionContext::SecretExposeScoped)
                .unwrap_err()
                .diag_code(),
            DiagCode::ESecExposeCps
        );
        assert_eq!(
            check_cps_boundary(&open_row, ExecutionContext::ZoneA).unwrap_err(),
            EffectRowError::CpsInNonCps {
                code: E_EFF_CPS_IN_NONCPS,
                context: ExecutionContext::ZoneA,
                offending_effects: BTreeSet::new(),
                open_tail: Some("e".to_owned()),
            }
        );
        let custom_set = BTreeSet::from(["DbTxnSuspend".to_owned()]);
        assert!(
            check_cps_boundary_with_custom(
                &EffectRow::closed(["DbTxnSuspend"]),
                ExecutionContext::NonCpsSync,
                &custom_set
            )
            .is_err()
        );
    }
}
