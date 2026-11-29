// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

//! Canonical `std.prelude` and 37-Module `std.*` Static Signature Registry for Gift 0.1.0.
//!
//! Provides a strictly deterministic, zero-`unsafe` static registry of:
//!
//!   Auto-imported `std.prelude` types, constructors, and coherent effects
//!
//!   Canonical P1 core prelude symbols (`CORE_P1_PRELUDE_SYMBOLS`) eliminating
//!   repetitive top-of-file `bind` boilerplate in `.gift` sources
//!
//!   Zero-keyword deterministic bounded iteration method combinators
//!   (`DETERMINISTIC_ITER_COMBINATORS`)
//!
//!   All 37 on-disk `std.*` modules: 30 canonical modules plus 4 helper modules
//!   (`std.ffi`, `std.test`, `std.console`, `std.fs`) and 3 core kernel modules (`std.core`, `std.security`, `std.float`)
//!
//!   Layer-2 function signatures (`StdFnSig`) encoding required effect capabilities
//!   and taint-boundary (`returns_untrusted`) contracts.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Deterministic collections: `BTreeMap`/`BTreeSet` when ordering is required, and deterministic fixed-seed `O(1)` `DetHashMap`/`DetHashSet` when ordering is not required (zero randomized `RandomState`/`DefaultHasher`)
//!
//!   Zero ambient authority: every effectful or boundary-crossing call declares its
//!   exact `required_effect` and whether its return value is wrapped in `Untrusted<T>`.

use serde::Serialize;

mod catalog;
mod embedded;
mod queries;
mod signatures;
pub mod std_bindings;
#[cfg(test)]
mod tests;

pub use catalog::{
    CANONICAL_STD_MODULES, CORE_KERNEL_STD_MODULES, CORE_P1_PRELUDE_SYMBOLS,
    DETERMINISTIC_ITER_COMBINATORS, Eb3StdTier, HELPER_STD_MODULES, STD_PRELUDE_SYMBOLS,
    classify_std_module_tier,
};
pub use embedded::{StdModuleExports, embedded_std_source, extract_std_exports};
pub use queries::{
    STD_PORT_BOUNDARY_SIGNATURES, core_p1_prelude_symbols, deterministic_iter_combinators,
    is_core_prelude_symbol, is_deterministic_iter_combinator, is_prelude_symbol, lookup_std_fn,
    module_functions, std_fn_registry, std_fn_registry_by_module, std_module_catalog,
    std_prelude_symbols, untrusted_boundary_fns,
};
pub use signatures::STD_FN_SIGNATURES;

/// Static Layer-2 signature record for a canonical Gift 0.1.0 standard-library function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdFnSig {
    /// Canonical module path (e.g. `"std.db"`, `"std.ai"`, `"std.ffi"`).
    pub module: &'static str,
    /// Unqualified function name within `module` (e.g. `"commit_serializable_idempotent"`, `"evaluate_policy_gate"`, `"call_zone_c_adapter"`).
    pub name: &'static str,
    /// Parameter list as declared in the canonical `std/*.gift` source.
    pub params: &'static str,
    /// Return type as declared in the canonical `std/*.gift` source.
    pub return_ty: &'static str,
    /// Required Layer-2 effect capability (e.g. `"Pure"`, `"Db"`, `"ModelGateway, HitlReviewQueue"`, `"ZoneCHost"`).
    pub required_effect: &'static str,
    /// `true` when the return value crosses an untrusted boundary and must be typed `Untrusted<T>`.
    pub returns_untrusted: bool,
}

impl StdFnSig {
    /// Constructs a backwards-compatible `StdFnSig` constant entry with empty parameter and return-type strings.
    pub const fn new(
        module: &'static str,
        name: &'static str,
        required_effect: &'static str,
        returns_untrusted: bool,
    ) -> Self {
        Self {
            module,
            name,
            params: "",
            return_ty: "",
            required_effect,
            returns_untrusted,
        }
    }

    /// Constructs a complete `StdFnSig` constant entry including source-aligned `params` and `return_ty`.
    pub const fn with_signature(
        module: &'static str,
        name: &'static str,
        params: &'static str,
        return_ty: &'static str,
        required_effect: &'static str,
        returns_untrusted: bool,
    ) -> Self {
        Self {
            module,
            name,
            params,
            return_ty,
            required_effect,
            returns_untrusted,
        }
    }
}
