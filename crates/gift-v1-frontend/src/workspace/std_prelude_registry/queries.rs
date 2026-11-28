// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

//! Deterministic `BTreeMap`/`BTreeSet` query helpers and port-boundary signature lookups
//! over the `std.prelude` and 34-module `std.*` registry.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    CANONICAL_STD_MODULES, CORE_KERNEL_STD_MODULES, CORE_P1_PRELUDE_SYMBOLS,
    DETERMINISTIC_ITER_COMBINATORS, HELPER_STD_MODULES, STD_FN_SIGNATURES, STD_PRELUDE_SYMBOLS,
    StdFnSig,
};

/// Returns the deterministic catalog of all 34 on-disk `std.*` modules:
/// 30 canonical modules, 2 helper modules (`std.ffi`, `std.test`), and
/// 2 core kernel modules (`std.core`, `std.security`).
pub fn std_module_catalog() -> BTreeSet<&'static str> {
    let mut modules = BTreeSet::new();
    for module in CANONICAL_STD_MODULES {
        modules.insert(module);
    }
    for helper in HELPER_STD_MODULES {
        modules.insert(helper);
    }
    for core_kernel in CORE_KERNEL_STD_MODULES {
        modules.insert(core_kernel);
    }
    modules
}

/// Returns the deterministic set of auto-imported `std.prelude` symbols.
pub fn std_prelude_symbols() -> BTreeSet<&'static str> {
    STD_PRELUDE_SYMBOLS.iter().copied().collect()
}

/// Returns `true` if `symbol` is auto-imported via `std.prelude`.
pub fn is_prelude_symbol(symbol: &str) -> bool {
    std_prelude_symbols().contains(symbol)
}

/// Returns the deterministic set of P1 core auto-imported prelude symbols.
pub fn core_p1_prelude_symbols() -> BTreeSet<&'static str> {
    CORE_P1_PRELUDE_SYMBOLS.iter().copied().collect()
}

/// Returns `true` if `name` is a canonical P1 core prelude symbol auto-imported
/// without explicit `bind` statements.
pub fn is_core_prelude_symbol(name: &str) -> bool {
    CORE_P1_PRELUDE_SYMBOLS.contains(&name)
}

/// Returns the deterministic set of zero-keyword bounded iteration combinators.
pub fn deterministic_iter_combinators() -> BTreeSet<&'static str> {
    DETERMINISTIC_ITER_COMBINATORS.iter().copied().collect()
}

/// Returns `true` if `name` is a registered zero-keyword deterministic bounded
/// iteration method combinator (`rev`, `step`, `indexed`, `take`, `filter`, `map`, `fold`).
pub fn is_deterministic_iter_combinator(name: &str) -> bool {
    DETERMINISTIC_ITER_COMBINATORS.contains(&name)
}

/// Builds the complete deterministic flat `BTreeMap` index of `(module, name) -> StdFnSig`.
pub fn std_fn_registry() -> BTreeMap<(&'static str, &'static str), StdFnSig> {
    let mut registry = BTreeMap::new();
    for sig in STD_FN_SIGNATURES {
        registry.insert((sig.module, sig.name), *sig);
    }
    registry
}

/// Builds a two-level deterministic `BTreeMap` index grouped by `module -> name -> StdFnSig`.
pub fn std_fn_registry_by_module() -> BTreeMap<&'static str, BTreeMap<&'static str, StdFnSig>> {
    let mut by_module: BTreeMap<&'static str, BTreeMap<&'static str, StdFnSig>> = BTreeMap::new();
    for sig in STD_FN_SIGNATURES {
        by_module
            .entry(sig.module)
            .or_default()
            .insert(sig.name, *sig);
    }
    by_module
}

/// Static Layer-2 untrusted port boundary signatures exposed by `std.ai` (`port ModelGateway`)
/// and `std.ffi` (`port ZoneCHost`). Kept distinct from `STD_FN_SIGNATURES` so the 1:1 bijection
/// between `STD_FN_SIGNATURES` and top-level `fn` declarations in `std/*.gift` remains exact
/// while `lookup_std_fn` resolves canonical port-boundary taint contracts.
pub const STD_PORT_BOUNDARY_SIGNATURES: &[StdFnSig] = &[
    StdFnSig::with_signature(
        "std.ai",
        "propose",
        "model_id: Text, prompt_hash: Text, now_ms: Int",
        "Outcome<Untrusted<UntrustedProposal>, AiError>",
        "Ai",
        true,
    ),
    StdFnSig::with_signature(
        "std.ffi",
        "call_host",
        "spec: HostAdapterSpec, frame: FfiCallFrame",
        "Outcome<Untrusted<RawHostOutput>, FfiError>",
        "Ffi",
        true,
    ),
];

/// Looks up the static Layer-2 signature for `module::name`, checking both
/// top-level `std.*` function signatures and canonical untrusted port boundary
/// operations (`std.ai::propose`, `std.ffi::call_host`).
pub fn lookup_std_fn(module: &str, name: &str) -> Option<StdFnSig> {
    std_fn_registry_by_module()
        .get(module)
        .and_then(|fns| fns.get(name).copied())
        .or_else(|| {
            STD_PORT_BOUNDARY_SIGNATURES
                .iter()
                .find(|sig| sig.module == module && sig.name == name)
                .copied()
        })
}

/// Returns all registered `StdFnSig` entries belonging to `module` in deterministic order.
pub fn module_functions(module: &str) -> Vec<StdFnSig> {
    std_fn_registry_by_module()
        .remove(module)
        .map(|fns| fns.into_values().collect())
        .unwrap_or_default()
}

/// Returns all registered `StdFnSig` entries whose return value is tainted (`returns_untrusted == true`).
pub fn untrusted_boundary_fns() -> Vec<StdFnSig> {
    std_fn_registry()
        .into_values()
        .filter(|sig| sig.returns_untrusted)
        .collect()
}
