#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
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
    /// Returns `true` if this execution context permits suspending/CPS effects.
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
    /// Maps this effect-row error to its canonical compiler [`DiagCode`].
    #[must_use]
    pub const fn diag_code(&self) -> DiagCode {
        match self {
            Self::CpsInNonCps {
                context: ExecutionContext::SecretExposeScoped,
                ..
            } => DiagCode::ESecExposeCps,
            Self::CpsInNonCps { .. } => DiagCode::EEffCpsInNoncps,
            Self::UnhandledEffects { .. } => DiagCode::EEffUndeclared,
            Self::ConflictingRowTails { .. } | Self::RowTailMismatch { .. } => {
                DiagCode::EEffRowMismatch
            }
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
    /// Returns an empty, closed (pure) [`EffectRow`].
    #[must_use]
    pub const fn pure() -> Self {
        Self {
            effects: BTreeSet::new(),
            tail: None,
        }
    }

    /// Constructs a closed [`EffectRow`] containing `effects` and no tail variable.
    #[must_use]
    pub fn closed<I: IntoIterator<Item = S>, S: Into<String>>(effects: I) -> Self {
        Self {
            effects: collect_set(effects),
            tail: None,
        }
    }

    /// Constructs an open [`EffectRow`] containing `effects` and polymorphic `tail`.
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

    /// Returns `true` if this row has no effects and no open tail variable.
    #[must_use]
    pub fn is_pure(&self) -> bool {
        self.effects.is_empty() && self.tail.is_none()
    }

    /// Returns `true` if this row has no open tail variable.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.tail.is_none()
    }

    /// Returns `true` if this row carries an open tail variable.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.tail.is_some()
    }

    /// Returns `true` if `effect` is explicitly listed in this row.
    #[must_use]
    pub fn contains(&self, effect: &str) -> bool {
        self.effects.contains(effect)
    }

    /// Inserts `effect` into this row's concrete effect set.
    pub fn insert(&mut self, effect: impl Into<String>) {
        self.effects.insert(effect.into());
    }

    /// Returns the union of `self` and `other`, unifying compatible row tails.
    ///
    /// # Errors
    ///
    /// Returns [`EffectRowError::ConflictingRowTails`] if both rows have distinct open tail
    /// variables.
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

    /// Substitutes tail variable `var` with `replacement` when `self.tail` matches `var`.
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
    /// Constructs a handler that discharges `effects` without introducing new effects.
    #[must_use]
    pub fn discharging<I: IntoIterator<Item = S>, S: Into<String>>(effects: I) -> Self {
        Self {
            handled: collect_set(effects),
            introduced: EffectRow::pure(),
        }
    }

    /// Attaches an `introduced` effect row to this handler and returns the updated handler.
    #[must_use]
    pub fn with_introduced(mut self, introduced: EffectRow) -> Self {
        self.introduced = introduced;
        self
    }

    /// Composes `self` with `other`, combining handled effects and taking the union of introduced rows.
    ///
    /// # Errors
    ///
    /// Returns [`EffectRowError::ConflictingRowTails`] if the introduced rows of `self` and
    /// `other` have distinct open tail variables.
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
///
/// # Errors
///
/// Returns [`EffectRowError::ConflictingRowTails`] if `body` and `handler.introduced` have
/// distinct open tail variables.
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
///
/// # Errors
///
/// Returns [`EffectRowError::UnhandledEffects`] if `actual` contains effects absent from
/// `allowed`, or [`EffectRowError::RowTailMismatch`] if an open tail in `actual` is not
/// matched by `allowed`.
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
///
/// # Errors
///
/// Returns [`EffectRowError::CpsInNonCps`] if `context` forbids CPS effects and `row`
/// contains a suspending/CPS effect or an open tail variable.
pub fn check_cps_boundary(
    row: &EffectRow,
    context: ExecutionContext,
) -> Result<(), EffectRowError> {
    check_cps_boundary_with_custom(row, context, &BTreeSet::new())
}

/// Checks the CPS boundary while additionally treating `extra_cps_effects` as CPS effects.
///
/// # Errors
///
/// Returns [`EffectRowError::CpsInNonCps`] if `context` forbids CPS effects and `row`
/// contains a built-in or custom CPS effect or an open tail variable.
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
#[path = "row_effects_tests.rs"]
mod tests;
