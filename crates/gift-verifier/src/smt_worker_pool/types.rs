// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::fmt;

/// Maximum byte size accepted for a single SMT-LIB2 response S-expression (16 MiB).
pub const MAX_SMT_SEXPR_BYTES: usize = 16 * 1024 * 1024;
/// Maximum parenthesis nesting depth accepted for SMT-LIB2 inputs and responses.
pub const MAX_SMT_SEXPR_DEPTH: i64 = 512;
/// Hard upper bound on concurrent SMT worker slots to keep the worker pool strictly bounded.
pub const MAX_SMT_POOL_SIZE: usize = 64;

/// Supported external SMT-LIB2 solver backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SmtSolverKind {
    Z3,
    Cvc5,
}

impl SmtSolverKind {
    /// Returns the default executable name for this solver.
    #[inline]
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::Z3 => "z3",
            Self::Cvc5 => "cvc5",
        }
    }

    /// Builds deterministic child-process launch arguments (binding timeout, memory cap, proof mode, and random seed).
    pub fn default_args(self, cfg: &SmtWorkerConfig) -> Vec<String> {
        let timeout_secs = cfg.timeout_ms.saturating_add(999) / 1000;
        let timeout_secs = if timeout_secs == 0 { 1 } else { timeout_secs };
        match self {
            Self::Z3 => {
                let mut args = vec![
                    "-smt2".to_owned(),
                    "-in".to_owned(),
                    format!("-T:{timeout_secs}"),
                    format!("-memory:{}", cfg.memory_limit_mb),
                    format!("sat.random_seed={}", cfg.random_seed),
                    format!("smt.random_seed={}", cfg.random_seed),
                ];
                if cfg.produce_proofs {
                    args.push("proof=true".to_owned());
                }
                args
            }
            Self::Cvc5 => {
                let mut args = vec![
                    "--lang=smt2".to_owned(),
                    "--incremental".to_owned(),
                    format!("--tlimit-per={}", cfg.timeout_ms),
                    format!("--seed={}", cfg.random_seed),
                ];
                if cfg.produce_unsat_cores {
                    args.push("--produce-unsat-cores".to_owned());
                }
                if cfg.produce_proofs {
                    args.push("--produce-proofs".to_owned());
                    args.push("--proof-format=alethe".to_owned());
                }
                args
            }
        }
    }
}

/// Configuration for the persistent SMT worker pool (including deterministic timeout in ms, memory cap, and S-expression bounds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtWorkerConfig {
    pub solver: SmtSolverKind,
    pub binary_path: Option<String>,
    pub pool_size: usize,
    pub timeout_ms: u64,
    pub memory_limit_mb: u64,
    pub random_seed: u32,
    pub produce_unsat_cores: bool,
    pub produce_proofs: bool,
    pub allow_in_memory_fallback: bool,
    pub max_sexpr_bytes: usize,
    pub max_sexpr_depth: i64,
}

impl Default for SmtWorkerConfig {
    fn default() -> Self {
        Self {
            solver: SmtSolverKind::Z3,
            binary_path: None,
            pool_size: 2,
            timeout_ms: 5_000,
            memory_limit_mb: 512,
            random_seed: 0,
            produce_unsat_cores: true,
            produce_proofs: true,
            allow_in_memory_fallback: false,
            max_sexpr_bytes: MAX_SMT_SEXPR_BYTES,
            max_sexpr_depth: MAX_SMT_SEXPR_DEPTH,
        }
    }
}

impl SmtWorkerConfig {
    /// Constructs the default deterministic configuration for the specified solver.
    pub fn for_solver(solver: SmtSolverKind) -> Self {
        Self {
            solver,
            ..Self::default()
        }
    }

    #[inline]
    pub const fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    #[inline]
    pub const fn with_memory_limit_mb(mut self, memory_limit_mb: u64) -> Self {
        self.memory_limit_mb = memory_limit_mb;
        self
    }

    #[inline]
    pub const fn with_pool_size(mut self, pool_size: usize) -> Self {
        self.pool_size = pool_size;
        self
    }

    #[inline]
    pub const fn with_in_memory_fallback(mut self, allow: bool) -> Self {
        self.allow_in_memory_fallback = allow;
        self
    }

    #[inline]
    pub const fn with_max_sexpr_bytes(mut self, max_sexpr_bytes: usize) -> Self {
        self.max_sexpr_bytes = max_sexpr_bytes;
        self
    }

    #[inline]
    pub const fn with_max_sexpr_depth(mut self, max_sexpr_depth: i64) -> Self {
        self.max_sexpr_depth = max_sexpr_depth;
        self
    }

    /// Validates configuration bounds (fail-closed on zero or unbounded caps).
    pub fn validate(&self) -> Result<(), SmtPoolError> {
        if self.pool_size == 0 {
            return Err(SmtPoolError::InvalidConfig(
                "pool_size must be at least 1".to_owned(),
            ));
        }
        if self.pool_size > MAX_SMT_POOL_SIZE {
            return Err(SmtPoolError::InvalidConfig(format!(
                "pool_size must not exceed {MAX_SMT_POOL_SIZE}"
            )));
        }
        if self.memory_limit_mb < 16 {
            return Err(SmtPoolError::InvalidConfig(
                "memory_limit_mb must be at least 16 MiB".to_owned(),
            ));
        }
        if self.max_sexpr_bytes == 0 || self.max_sexpr_bytes > MAX_SMT_SEXPR_BYTES {
            return Err(SmtPoolError::InvalidConfig(format!(
                "max_sexpr_bytes must be within 1..={MAX_SMT_SEXPR_BYTES}"
            )));
        }
        if self.max_sexpr_depth <= 0 || self.max_sexpr_depth > MAX_SMT_SEXPR_DEPTH {
            return Err(SmtPoolError::InvalidConfig(format!(
                "max_sexpr_depth must be within 1..={MAX_SMT_SEXPR_DEPTH}"
            )));
        }
        Ok(())
    }

    #[inline]
    pub(super) fn resolved_binary(&self) -> &str {
        self.binary_path
            .as_deref()
            .unwrap_or_else(|| self.solver.binary_name())
    }
}

/// Result of a single SMT-LIB2 query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtQueryResult {
    Sat,
    Unsat {
        unsat_core: Vec<String>,
        alethe_proof: Option<String>,
    },
    Unknown(String),
}

/// Named assertion for `(assert (! <expr> :named <label>))`, unsat cores, and MARCO MUS extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedAssertion {
    pub label: String,
    pub expr: String,
}

impl NamedAssertion {
    #[inline]
    pub fn new(label: impl Into<String>, expr: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            expr: expr.into(),
        }
    }

    /// Renders this assertion as an SMT-LIB2 named assertion statement.
    #[inline]
    pub fn to_smtlib2(&self) -> String {
        format!("(assert (! {} :named {}))", self.expr, self.label)
    }
}

/// Result of single-MUS extraction via MARCO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoMusResult {
    pub mus_labels: Vec<String>,
    pub alethe_proof: Option<String>,
    pub solver_queries: usize,
}

/// Result of multi-MUS enumeration via MARCO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoEnumResult {
    pub muses: Vec<Vec<String>>,
    pub mcses: Vec<Vec<String>>,
    pub solver_queries: usize,
}

/// Error type for SMT worker pool and protocol operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtPoolError {
    InvalidConfig(String),
    SpawnFailed { binary: String, detail: String },
    IoFailure(String),
    ProtocolError(String),
    Timeout { timeout_ms: u64, detail: String },
    WorkerPoisoned,
    FormulaSatisfiable,
    SolverUnknown(String),
}

impl fmt::Display for SmtPoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid SMT worker config: {msg}"),
            Self::SpawnFailed { binary, detail } => {
                write!(f, "failed to spawn SMT solver `{binary}`: {detail}")
            }
            Self::IoFailure(msg) => write!(f, "SMT worker I/O error: {msg}"),
            Self::ProtocolError(msg) => write!(f, "SMT-LIB2 protocol error: {msg}"),
            Self::Timeout { timeout_ms, detail } => {
                write!(f, "SMT worker timed out after {timeout_ms}ms: {detail}")
            }
            Self::WorkerPoisoned => write!(f, "SMT worker pool mutex poisoned"),
            Self::FormulaSatisfiable => {
                write!(
                    f,
                    "formula is satisfiable; no minimal unsatisfiable subset exists"
                )
            }
            Self::SolverUnknown(reason) => write!(f, "SMT solver returned unknown: {reason}"),
        }
    }
}

impl std::error::Error for SmtPoolError {}
