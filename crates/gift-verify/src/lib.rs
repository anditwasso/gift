#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

//! Wall 1 Layer 2 formal verification engine (`gift-verify`, `#![forbid(unsafe_code)]`).
//!
//! Strictly orthogonal to `gift-mem` and `gift-effect`, depending only on `gift-ir`.
//! Orchestrates congruence/EUF arithmetic, MARCO MUS/MCS diagnosis, solver portfolio
//! dispatch, and `GFC3-v1` proof-certificate emission (`gfc3_emit`) for independent
//! Wall 2 checking (`gift-tcb-core`). Enforces deterministic budgets via `op_count`
//! and solver `rlimit` (excluding wall-clock timers) and emits `E-VER-*` diagnostics.

pub mod congruence_euf_arith;
pub mod decide_hole;
pub mod e2e_bridge;
pub mod gfc3_emit;
pub mod marco_mus;
pub mod portfolio;
pub mod range_cert;
pub mod smtlib;
pub mod vc_gen;

pub use vc_gen::compile_module_contracts_to_vc;

/// Reason a verification budget was exhausted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BudgetExhausted {
    /// Deterministic solver operation counter exceeded `max_op_count`.
    OpCountLimit { used: u64, max: u64 },
    /// Deterministic solver resource limit (`rlimit`) exceeded `max_rlimit`.
    RlimitLimit { used: u64, max: u64 },
}

/// Deterministic verification budget metered solely by `op_count` and `rlimit`.
///
/// Wall-clock timers are excluded so verification verdicts remain reproducible across
/// machines and CI environments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VerifyBudget {
    pub max_op_count: u64,
    pub max_rlimit: u64,
    pub used_op_count: u64,
    pub used_rlimit: u64,
}

impl VerifyBudget {
    /// Creates a fresh deterministic budget with zero usage.
    #[must_use]
    pub const fn new(max_op_count: u64, max_rlimit: u64) -> Self {
        Self {
            max_op_count,
            max_rlimit,
            used_op_count: 0,
            used_rlimit: 0,
        }
    }

    /// Default deterministic budget for Tier 1 in-process solver checks.
    #[must_use]
    pub const fn tier1_default() -> Self {
        Self::new(100_000, 50_000)
    }

    /// Default deterministic budget for Tier 2 external SMT subprocess checks.
    #[must_use]
    pub const fn tier2_default() -> Self {
        Self::new(1_000_000, 500_000)
    }

    /// Charges deterministic solver operations.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetExhausted::OpCountLimit`] if the cumulative count exceeds `max_op_count`.
    pub fn charge_ops(&mut self, ops: u64) -> Result<(), BudgetExhausted> {
        let next = self.used_op_count.saturating_add(ops);
        self.used_op_count = next;
        if next > self.max_op_count {
            Err(BudgetExhausted::OpCountLimit {
                used: next,
                max: self.max_op_count,
            })
        } else {
            Ok(())
        }
    }

    /// Charges solver `rlimit` units.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetExhausted::RlimitLimit`] if the cumulative usage exceeds `max_rlimit`.
    pub fn charge_rlimit(&mut self, rlimit: u64) -> Result<(), BudgetExhausted> {
        let next = self.used_rlimit.saturating_add(rlimit);
        self.used_rlimit = next;
        if next > self.max_rlimit {
            Err(BudgetExhausted::RlimitLimit {
                used: next,
                max: self.max_rlimit,
            })
        } else {
            Ok(())
        }
    }

    /// Remaining deterministic operation budget.
    #[must_use]
    pub const fn remaining_ops(self) -> u64 {
        self.max_op_count.saturating_sub(self.used_op_count)
    }

    /// Remaining deterministic `rlimit` budget.
    #[must_use]
    pub const fn remaining_rlimit(self) -> u64 {
        self.max_rlimit.saturating_sub(self.used_rlimit)
    }

    /// Returns `true` if either `op_count` or `rlimit` has exceeded its maximum.
    #[must_use]
    pub const fn is_exhausted(self) -> bool {
        self.used_op_count > self.max_op_count || self.used_rlimit > self.max_rlimit
    }
}

/// Solver backend executing a verification obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SolverBackend {
    /// Fast, zero-IPC in-process Tier 1 solver (QF_IDL + Intervals + EUF + capped CDCL(T)).
    Tier1InProc,
    /// Persistent Z3 SMT-LIB2 subprocess worker (Tier 2/3).
    Z3Process,
    /// Persistent cvc5 SMT-LIB2 subprocess worker (Tier 2/3).
    Cvc5Process,
}

impl SolverBackend {
    /// Returns `true` if this backend runs in-process without spawning an external binary.
    #[must_use]
    pub const fn is_in_process(self) -> bool {
        matches!(self, Self::Tier1InProc)
    }

    /// Returns the solver tier (`1` for in-process, `2` for external SMT subprocesses).
    #[must_use]
    pub const fn tier(self) -> u8 {
        match self {
            Self::Tier1InProc => 1,
            Self::Z3Process | Self::Cvc5Process => 2,
        }
    }

    /// Returns the external executable name for subprocess backends, or `None` for in-process.
    #[must_use]
    pub const fn binary_name(self) -> Option<&'static str> {
        match self {
            Self::Tier1InProc => None,
            Self::Z3Process => Some("z3"),
            Self::Cvc5Process => Some("cvc5"),
        }
    }
}

/// Reason a verification query returned [`VerifyOutcome::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnknownReason {
    /// Deterministic `op_count` or `rlimit` budget was exceeded.
    BudgetExhausted(BudgetExhausted),
    /// Solver theory fragment was incomplete for the obligation.
    IncompleteTheory,
    /// Configured external backend binary was unavailable.
    BackendUnavailable,
}

/// Verification verdict produced by a [`SolverBackend`] under a [`VerifyBudget`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VerifyOutcome {
    /// Obligation was proved valid (negation is UNSAT).
    Proved {
        backend: SolverBackend,
        ops_used: u64,
        rlimit_used: u64,
    },
    /// Obligation was refuted with a concrete counterexample (negation is SAT).
    Refuted {
        backend: SolverBackend,
        counterexample_summary: String,
        ops_used: u64,
        rlimit_used: u64,
    },
    /// Verification could not conclude within the deterministic budget or theory fragment.
    Unknown {
        backend: SolverBackend,
        reason: UnknownReason,
        ops_used: u64,
        rlimit_used: u64,
    },
}

impl VerifyOutcome {
    /// Returns `true` iff the obligation was proved.
    #[must_use]
    pub const fn is_proved(&self) -> bool {
        matches!(self, Self::Proved { .. })
    }

    /// Returns `true` iff a counterexample was found.
    #[must_use]
    pub const fn is_refuted(&self) -> bool {
        matches!(self, Self::Refuted { .. })
    }

    /// Returns `true` iff the verdict is unknown.
    #[must_use]
    pub const fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown { .. })
    }

    /// Returns the backend that produced this outcome.
    #[must_use]
    pub const fn backend(&self) -> SolverBackend {
        match *self {
            Self::Proved { backend, .. }
            | Self::Refuted { backend, .. }
            | Self::Unknown { backend, .. } => backend,
        }
    }
}

pub use smtlib::{
    AntiTautologyWitness, ContractClauseKind, ContractObligation, check_non_vacuity,
    lower_module_contracts_to_obligations, verify_non_vacuous,
};

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "contract_lower_tests.rs"]
mod contract_lower_tests;
