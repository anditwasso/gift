// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Algebraic Effect Row Capability Attenuation (`Db.Tx <: Db`) & Zero-Cost
//! Static Evidence-Passing Lowering for Gift v1.0.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Sound capability attenuation partial order (`DbTx <: DbRead`, `NetFull <: NetAllowlist`,
//!   `∀c. c <: Pure`; strictly forbids capability escalation such as `DbRead -> DbTx`)
//!
//!   Zero-cost static-dispatch monomorphized Rust evidence-passing lowering
//!   (`pub fn <name><E: <Trait>>(ev: &mut E, ...)`, zero `dyn` / heap allocation)

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code emitted when a caller or handler attempts to escalate a capability
/// beyond what was statically granted.
pub const ERR_CAP_ESCALATION: &str = "E-CAP-ESCALATION";

/// Error code emitted when a callee requires an effect capability not satisfied
/// by the active handler environment.
pub const ERR_EFFECT_UNHANDLED: &str = "E-EFFECT-UNHANDLED";

/// Algebraic effect capability lattice elements for Gift v1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CapKind {
    Pure,
    DbRead,
    DbTx,
    NetAllowlist,
    NetFull,
    Io,
}

impl CapKind {
    /// Complete ordered list of all `CapKind` variants for exhaustive lattice checks.
    pub const ALL: [CapKind; 6] = [
        CapKind::Pure,
        CapKind::DbRead,
        CapKind::DbTx,
        CapKind::NetAllowlist,
        CapKind::NetFull,
        CapKind::Io,
    ];

    /// Canonical Gift v1.0 effect name.
    pub const fn gift_name(self) -> &'static str {
        match self {
            Self::Pure => "Pure",
            Self::DbRead => "Db.Read",
            Self::DbTx => "Db.Tx",
            Self::NetAllowlist => "Net.Allowlist",
            Self::NetFull => "Net.Full",
            Self::Io => "Io",
        }
    }

    /// Default Rust evidence trait name used for static-dispatch lowering.
    pub const fn default_evidence_trait(self) -> &'static str {
        match self {
            Self::Pure => "GiftPureEv",
            Self::DbRead => "GiftDbReadEv",
            Self::DbTx => "GiftDbTxEv",
            Self::NetAllowlist => "GiftNetAllowlistEv",
            Self::NetFull => "GiftNetFullEv",
            Self::Io => "GiftIoEv",
        }
    }

    /// Returns `true` if `self` can be safely attenuated to `target`.
    pub const fn can_attenuate_to(self, target: Self) -> bool {
        can_attenuate(self, target)
    }
}

impl fmt::Display for CapKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.gift_name())
    }
}

/// Checks whether a granted capability `from` may be safely attenuated to a
/// requested capability `to` (`from <: to` in the capability attenuation order).
///
/// Permitted attenuations:
///
///   Reflexive: `c -> c` for all `c`
///
///   Database narrowing: `DbTx -> DbRead` (`Db.Tx <: Db.Read`)
///
///   Network narrowing: `NetFull -> NetAllowlist` (`Net.Full <: Net.Allowlist`)
///
///   Dropping effects: `c -> Pure` for all `c`
///
/// All escalations (including `DbRead -> DbTx`, `NetAllowlist -> NetFull`,
/// `Pure -> <effect>`, and cross-domain coercions) return `false`.
pub const fn can_attenuate(from: CapKind, to: CapKind) -> bool {
    match (from, to) {
        // Any capability may be attenuated to Pure.
        (_, CapKind::Pure) => true,
        // Reflexivity.
        (CapKind::DbRead, CapKind::DbRead)
        | (CapKind::DbTx, CapKind::DbTx)
        | (CapKind::NetAllowlist, CapKind::NetAllowlist)
        | (CapKind::NetFull, CapKind::NetFull)
        | (CapKind::Io, CapKind::Io) => true,
        // Strict monotonic narrowing edges.
        (CapKind::DbTx, CapKind::DbRead) => true,
        (CapKind::NetFull, CapKind::NetAllowlist) => true,
        // Everything else is an illegal capability escalation or cross-domain forge.
        _ => false,
    }
}

/// Verifies that `granted` can be statically attenuated to `requested`.
///
/// Returns `Ok(())` if `can_attenuate(granted, requested)` holds, or
/// `Err("E-CAP-ESCALATION: ...")` if the requested capability would escalate
/// authority beyond what was granted.
pub fn verify_capability_attenuation(granted: CapKind, requested: CapKind) -> Result<(), String> {
    if can_attenuate(granted, requested) {
        Ok(())
    } else {
        Err(format!(
            "{ERR_CAP_ESCALATION}: cannot attenuate granted capability `{granted}` ({granted:?}) to requested capability `{requested}` ({requested:?})"
        ))
    }
}

/// Lowers an effectful Gift v1.0 function to zero-cost static-dispatch
/// monomorphized Rust evidence-passing code (zero `dyn`, zero heap allocation).
///
/// Emits:
/// ```text
/// pub fn <fn_name><E: <cap_trait>>(ev: &mut E, <param>: i128) -> i128 {
///     <body_rust>
/// }
/// ```
pub fn lower_effect_fn_to_rust_evidence(
    fn_name: &str,
    cap_trait: &str,
    param: &str,
    body_rust: &str,
) -> String {
    let trimmed = body_rust.trim();
    let indented_body = if trimmed.is_empty() {
        "    0".to_string()
    } else {
        trimmed
            .lines()
            .map(|line| {
                if line.trim().is_empty() {
                    String::new()
                } else {
                    format!("    {line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        "pub fn {fn_name}<E: {cap_trait}>(ev: &mut E, {param}: i128) -> i128 {{\n{indented_body}\n}}"
    )
}

/// Canonical, deterministically ordered set of algebraic effect capabilities.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EffectRow {
    capabilities: BTreeSet<CapKind>,
}

impl EffectRow {
    /// Creates an empty (pure) effect row.
    pub fn pure() -> Self {
        Self {
            capabilities: BTreeSet::new(),
        }
    }

    /// Creates an effect row from an iterator of capabilities, normalizing away
    /// redundant `Pure` markers.
    pub fn from_caps(caps: impl IntoIterator<Item = CapKind>) -> Self {
        let mut set = BTreeSet::new();
        for cap in caps {
            if cap != CapKind::Pure {
                set.insert(cap);
            }
        }
        Self { capabilities: set }
    }

    /// Inserts a capability into this row (ignoring `Pure`).
    pub fn insert(&mut self, cap: CapKind) {
        if cap != CapKind::Pure {
            self.capabilities.insert(cap);
        }
    }

    /// Returns the ordered set of non-pure capabilities in this row.
    pub fn capabilities(&self) -> &BTreeSet<CapKind> {
        &self.capabilities
    }

    /// Returns `true` if this row has no non-pure effects.
    pub fn is_pure(&self) -> bool {
        self.capabilities.is_empty()
    }

    /// Computes the deterministic union of two effect rows.
    pub fn union(&self, other: &Self) -> Self {
        let mut merged = self.capabilities.clone();
        merged.extend(other.capabilities.iter().copied());
        Self {
            capabilities: merged,
        }
    }

    /// Returns `true` if every capability required by `requested` is satisfied
    /// via attenuation from at least one capability granted in `self`.
    pub fn can_attenuate_to(&self, requested: &Self) -> bool {
        requested.capabilities.iter().all(|&req| {
            req == CapKind::Pure
                || self
                    .capabilities
                    .iter()
                    .any(|&granted| can_attenuate(granted, req))
        })
    }

    /// Verifies that `self` (the granted row) can safely attenuate to `requested`.
    pub fn verify_attenuation_to(&self, requested: &Self) -> Result<(), String> {
        for &req in &requested.capabilities {
            if req == CapKind::Pure {
                continue;
            }
            let satisfied = self
                .capabilities
                .iter()
                .any(|&granted| can_attenuate(granted, req));
            if !satisfied {
                let granted_list: Vec<String> = self
                    .capabilities
                    .iter()
                    .map(|c| c.gift_name().to_string())
                    .collect();
                let granted_desc = if granted_list.is_empty() {
                    "Pure".to_string()
                } else {
                    granted_list.join(", ")
                };
                return Err(format!(
                    "{ERR_CAP_ESCALATION}: granted effect row {{{granted_desc}}} cannot satisfy requested capability `{req}` ({req:?})"
                ));
            }
        }
        Ok(())
    }

    /// Formats the Rust static-dispatch trait bound list for this effect row
    /// (zero `dyn`, deterministic `BTreeSet` order).
    pub fn rust_trait_bounds(&self) -> String {
        if self.capabilities.is_empty() {
            CapKind::Pure.default_evidence_trait().to_string()
        } else {
            self.capabilities
                .iter()
                .map(|cap| cap.default_evidence_trait())
                .collect::<Vec<_>>()
                .join(" + ")
        }
    }
}

/// Deterministic environment tracking named function effect rows and
/// lowered zero-cost evidence-passing Rust definitions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectLoweringEnv {
    fn_effects: BTreeMap<String, EffectRow>,
    handler_caps: BTreeMap<String, CapKind>,
    lowered_items: BTreeMap<String, String>,
}

impl EffectLoweringEnv {
    /// Creates an empty lowering environment.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a named function with its declared effect row.
    pub fn register_fn(&mut self, fn_name: impl Into<String>, row: EffectRow) {
        self.fn_effects.insert(fn_name.into(), row);
    }

    /// Registers a named handler providing a specific capability.
    pub fn register_handler(&mut self, handler_name: impl Into<String>, cap: CapKind) {
        self.handler_caps.insert(handler_name.into(), cap);
    }

    /// Verifies that `caller` may invoke `callee` without capability escalation.
    pub fn verify_call_attenuation(&self, caller: &str, callee: &str) -> Result<(), String> {
        let caller_row = self
            .fn_effects
            .get(caller)
            .ok_or_else(|| format!("{ERR_EFFECT_UNHANDLED}: unknown caller function `{caller}`"))?;
        let callee_row = self
            .fn_effects
            .get(callee)
            .ok_or_else(|| format!("{ERR_EFFECT_UNHANDLED}: unknown callee function `{callee}`"))?;
        caller_row.verify_attenuation_to(callee_row)
    }

    /// Verifies that a registered handler can supply `requested` capability via attenuation.
    pub fn verify_handler_attenuation(
        &self,
        handler_name: &str,
        requested: CapKind,
    ) -> Result<(), String> {
        let &granted = self.handler_caps.get(handler_name).ok_or_else(|| {
            format!("{ERR_EFFECT_UNHANDLED}: unknown effect handler `{handler_name}`")
        })?;
        verify_capability_attenuation(granted, requested)
    }

    /// Verifies capability attenuation (`granted -> requested`), lowers the
    /// function to zero-cost static-dispatch Rust evidence-passing code, and
    /// records the lowered item in deterministic `BTreeMap` order.
    pub fn lower_attenuated_fn(
        &mut self,
        fn_name: &str,
        granted: CapKind,
        requested: CapKind,
        cap_trait: &str,
        param: &str,
        body_rust: &str,
    ) -> Result<String, String> {
        verify_capability_attenuation(granted, requested)?;
        let lowered = lower_effect_fn_to_rust_evidence(fn_name, cap_trait, param, body_rust);
        self.fn_effects
            .insert(fn_name.to_string(), EffectRow::from_caps([requested]));
        self.lowered_items
            .insert(fn_name.to_string(), lowered.clone());
        Ok(lowered)
    }

    /// Returns all lowered functions in deterministic key order.
    pub fn lowered_items(&self) -> &BTreeMap<String, String> {
        &self.lowered_items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_attenuation_is_reflexive_transitive_and_antisymmetric() {
        // Reflexivity
        for &c in &CapKind::ALL {
            assert!(
                can_attenuate(c, c),
                "expected reflexive attenuation for {c:?}"
            );
            assert!(can_attenuate(c, CapKind::Pure), "expected {c:?} -> Pure");
        }

        // Transitivity
        for &a in &CapKind::ALL {
            for &b in &CapKind::ALL {
                for &c in &CapKind::ALL {
                    if can_attenuate(a, b) && can_attenuate(b, c) {
                        assert!(
                            can_attenuate(a, c),
                            "transitivity violated for {a:?} -> {b:?} -> {c:?}"
                        );
                    }
                }
            }
        }

        // Antisymmetry
        for &a in &CapKind::ALL {
            for &b in &CapKind::ALL {
                if can_attenuate(a, b) && can_attenuate(b, a) {
                    assert_eq!(a, b, "antisymmetry violated for {a:?} and {b:?}");
                }
            }
        }
    }

    #[test]
    fn cap_attenuation_allows_narrowing_and_rejects_escalation() {
        assert!(can_attenuate(CapKind::DbTx, CapKind::DbRead));
        assert!(can_attenuate(CapKind::NetFull, CapKind::NetAllowlist));
        assert!(can_attenuate(CapKind::Io, CapKind::Pure));

        // Escalations MUST be rejected
        assert!(!can_attenuate(CapKind::DbRead, CapKind::DbTx));
        assert!(!can_attenuate(CapKind::NetAllowlist, CapKind::NetFull));
        assert!(!can_attenuate(CapKind::Pure, CapKind::DbRead));
        assert!(!can_attenuate(CapKind::Pure, CapKind::DbTx));
        assert!(!can_attenuate(CapKind::Pure, CapKind::NetAllowlist));
        assert!(!can_attenuate(CapKind::Pure, CapKind::NetFull));
        assert!(!can_attenuate(CapKind::Pure, CapKind::Io));

        // Cross-domain coercions MUST be rejected
        assert!(!can_attenuate(CapKind::DbTx, CapKind::NetAllowlist));
        assert!(!can_attenuate(CapKind::NetFull, CapKind::DbRead));
        assert!(!can_attenuate(CapKind::Io, CapKind::DbRead));
    }

    #[test]
    fn verify_capability_attenuation_emits_e_cap_escalation_error() {
        assert!(verify_capability_attenuation(CapKind::DbTx, CapKind::DbRead).is_ok());
        assert!(verify_capability_attenuation(CapKind::NetFull, CapKind::NetAllowlist).is_ok());
        assert!(verify_capability_attenuation(CapKind::DbRead, CapKind::Pure).is_ok());

        let err = verify_capability_attenuation(CapKind::DbRead, CapKind::DbTx)
            .expect_err("DbRead -> DbTx must fail with E-CAP-ESCALATION");
        assert!(
            err.starts_with("E-CAP-ESCALATION:"),
            "unexpected error format: {err}"
        );

        let net_err = verify_capability_attenuation(CapKind::NetAllowlist, CapKind::NetFull)
            .expect_err("NetAllowlist -> NetFull must fail with E-CAP-ESCALATION");
        assert!(
            net_err.starts_with("E-CAP-ESCALATION:"),
            "unexpected error format: {net_err}"
        );
    }

    #[test]
    fn lower_effect_fn_emits_zero_cost_static_dispatch_rust() {
        let code = lower_effect_fn_to_rust_evidence(
            "fetch_balance",
            "DbReadCap",
            "account_id",
            "ev.read_balance(account_id)",
        );
        assert!(
            code.starts_with(
                "pub fn fetch_balance<E: DbReadCap>(ev: &mut E, account_id: i128) -> i128 {"
            ),
            "unexpected signature: {code}"
        );
        assert!(code.contains("ev.read_balance(account_id)"));
        assert!(!code.contains("dyn"), "must never emit dyn trait objects");
        assert!(!code.contains("Box"), "must never emit heap Box allocation");
    }

    #[test]
    fn effect_row_and_lowering_env_enforce_attenuation() {
        let mut env = EffectLoweringEnv::new();
        env.register_fn(
            "tx_handler",
            EffectRow::from_caps([CapKind::DbTx, CapKind::NetFull]),
        );
        env.register_fn(
            "readonly_audit",
            EffectRow::from_caps([CapKind::DbRead, CapKind::NetAllowlist]),
        );
        env.register_fn("pure_helper", EffectRow::pure());

        assert!(
            env.verify_call_attenuation("tx_handler", "readonly_audit")
                .is_ok()
        );
        assert!(
            env.verify_call_attenuation("readonly_audit", "pure_helper")
                .is_ok()
        );

        let err = env
            .verify_call_attenuation("readonly_audit", "tx_handler")
            .expect_err("readonly_audit cannot escalate to tx_handler");
        assert!(err.starts_with("E-CAP-ESCALATION:"));

        let lowered = env
            .lower_attenuated_fn(
                "audit_account",
                CapKind::DbTx,
                CapKind::DbRead,
                "GiftDbReadEv",
                "acct",
                "ev.query(acct)",
            )
            .expect("DbTx -> DbRead attenuation must succeed");
        assert!(
            lowered
                .contains("pub fn audit_account<E: GiftDbReadEv>(ev: &mut E, acct: i128) -> i128")
        );
        assert_eq!(env.lowered_items().len(), 1);
    }
}
