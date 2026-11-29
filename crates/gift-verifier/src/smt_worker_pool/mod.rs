// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

mod in_memory;
mod pool;
mod protocol;
mod subprocess;
mod types;

#[cfg(test)]
mod tests;

pub use pool::SmtWorkerPool;
pub use protocol::{build_scoped_query_commands, build_session_prelude, parse_unsat_core_response};
pub use types::{
    MAX_SMT_POOL_SIZE, MAX_SMT_SEXPR_BYTES, MAX_SMT_SEXPR_DEPTH, MarcoEnumResult, MarcoMusResult,
    NamedAssertion, SmtPoolError, SmtQueryResult, SmtSolverKind, SmtWorkerConfig,
};
