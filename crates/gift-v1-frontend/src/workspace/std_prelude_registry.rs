// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

//! Canonical `std.prelude` and 34-Module `std.*` Static Signature Registry for Gift 0.1.0.
//!
//! Provides a strictly deterministic, zero-`unsafe` static registry of:
//! - Auto-imported `std.prelude` types, constructors, and coherent effects
//! - Canonical P1 core prelude symbols (`CORE_P1_PRELUDE_SYMBOLS`) eliminating
//!   repetitive top-of-file `bind` boilerplate in `.gift` sources
//! - Zero-keyword deterministic bounded iteration method combinators
//!   (`DETERMINISTIC_ITER_COMBINATORS`)
//! - All 34 on-disk `std.*` modules: 30 canonical modules plus `std.ffi` and `std.test`
//!   helpers and the 2 core kernel modules (`std.core`, `std.security`)
//! - Layer-2 function signatures (`StdFnSig`) encoding required effect capabilities
//!   and taint-boundary (`returns_untrusted`) contracts.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Zero ambient authority: every effectful or boundary-crossing call declares its
//!   exact `required_effect` and whether its return value is wrapped in `Untrusted<T>`.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Static Layer-2 signature record for a canonical Gift v1.0 standard-library function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdFnSig {
    /// Canonical module path (e.g. `"std.db"`, `"std.ai"`, `"std.ffi"`).
    pub module: &'static str,
    /// Unqualified function name within `module` (e.g. `"query"`, `"propose"`, `"call_host"`).
    pub name: &'static str,
    /// Required Layer-2 effect capability (e.g. `"Pure"`, `"Db"`, `"Db.Tx"`, `"Ai"`, `"Ffi"`).
    pub required_effect: &'static str,
    /// `true` when the return value crosses an untrusted boundary and must be typed `Untrusted<T>`.
    pub returns_untrusted: bool,
}

impl StdFnSig {
    /// Constructs a new `StdFnSig` constant entry.
    pub const fn new(
        module: &'static str,
        name: &'static str,
        required_effect: &'static str,
        returns_untrusted: bool,
    ) -> Self {
        Self {
            module,
            name,
            required_effect,
            returns_untrusted,
        }
    }
}

/// The 30 canonical `std.*` modules frozen for Gift v1.0.
pub const CANONICAL_STD_MODULES: [&str; 30] = [
    "std.mem",
    "std.collections",
    "std.math",
    "std.decimal",
    "std.units",
    "std.text",
    "std.bytes",
    "std.simd",
    "std.sync",
    "std.task",
    "std.stream",
    "std.time",
    "std.cron",
    "std.cps",
    "std.saga",
    "std.codec",
    "std.db",
    "std.events",
    "std.search",
    "std.analytics",
    "std.cdc",
    "std.reconcile",
    "std.net",
    "std.http",
    "std.auth",
    "std.crypto",
    "std.observe",
    "std.env",
    "std.ai",
    "std.ui",
];

/// Helper `std.*` modules registered alongside the 30 canonical modules.
pub const HELPER_STD_MODULES: [&str; 2] = ["std.ffi", "std.test"];

/// Core kernel `std.*` modules registered alongside the 30 canonical and 2 helper modules
/// to achieve 34/34 1:1 parity with `std/*.gift` on disk.
pub const CORE_KERNEL_STD_MODULES: [&str; 2] = ["std.core", "std.security"];

/// Minimal auto-imported `std.prelude` types, constructors, and coherent effects.
///
/// Scoped authority effects (`Db`, `Http`, `Clock`, `Ai`, `Ffi`, etc.) are intentionally
/// excluded and require explicit `use` imports.
pub const STD_PRELUDE_SYMBOLS: [&str; 35] = [
    "Unit",
    "Bool",
    "Int",
    "UInt",
    "Byte",
    "Char",
    "Float64",
    "Never",
    "ScaledI64",
    "RoundMode",
    "Text",
    "Bytes",
    "List",
    "Map",
    "Set",
    "Option",
    "Some",
    "None",
    "Result",
    "Ok",
    "Err",
    "Range",
    "Iter",
    "Ordering",
    "Less",
    "Equal",
    "Greater",
    "Untrusted",
    "view",
    "Eq",
    "Ord",
    "Hash",
    "Display",
    "Debug",
    "Into",
];

/// Canonical P1 core auto-imported prelude symbols available in every `.gift`
/// source file without repetitive top-of-file `bind` import boilerplate.
///
/// Scoped authority effects (`Db`, `Http`, `Clock`, `Ai`, `Ffi`, etc.) remain
/// strictly excluded and require explicit capability imports.
pub const CORE_P1_PRELUDE_SYMBOLS: [&str; 9] = [
    "Untrusted",
    "Outcome",
    "Option",
    "Result",
    "Decimal",
    "HalfEven",
    "Text",
    "Bytes",
    "Unit",
];

/// Zero-keyword deterministic bounded iteration method combinators registered on
/// Gift iterators and ranges:
/// - `.rev()`
/// - `.step(n)`
/// - `.indexed()`
/// - `.take(n)`
/// - `.filter(...)`
/// - `.map(...)`
/// - `.fold(...)`
pub const DETERMINISTIC_ITER_COMBINATORS: [&str; 7] = [
    "rev",
    "step",
    "indexed",
    "take",
    "filter",
    "map",
    "fold",
];

/// Complete static table of all 34 `std.*` module function signatures (30 canonical, `std.ffi`, `std.test`, `std.core`, and `std.security`).
pub const STD_FN_SIGNATURES: &[StdFnSig] = &[
    // 1. std.mem
    StdFnSig::new("std.mem", "arena_new", "Pure", false),
    StdFnSig::new("std.mem", "arena_alloc", "Pure", false),
    StdFnSig::new("std.mem", "arena_get", "Pure", false),
    StdFnSig::new("std.mem", "arena_get_mut", "Pure", false),
    StdFnSig::new("std.mem", "arena_disjoint_mut", "Pure", false),
    StdFnSig::new("std.mem", "arena_free", "Pure", false),
    // 2. std.collections
    StdFnSig::new("std.collections", "list_get", "Pure", false),
    StdFnSig::new("std.collections", "list_push", "Pure", false),
    StdFnSig::new("std.collections", "list_len", "Pure", false),
    StdFnSig::new("std.collections", "map_new", "Pure", false),
    StdFnSig::new("std.collections", "map_get", "Pure", false),
    StdFnSig::new("std.collections", "map_insert", "Pure", false),
    StdFnSig::new("std.collections", "set_new", "Pure", false),
    StdFnSig::new("std.collections", "set_contains", "Pure", false),
    StdFnSig::new("std.collections", "set_insert", "Pure", false),
    // 3. std.math
    StdFnSig::new("std.math", "abs", "Pure", false),
    StdFnSig::new("std.math", "min", "Pure", false),
    StdFnSig::new("std.math", "max", "Pure", false),
    StdFnSig::new("std.math", "clamp", "Pure", false),
    StdFnSig::new("std.math", "checked_add", "Pure", false),
    StdFnSig::new("std.math", "checked_sub", "Pure", false),
    StdFnSig::new("std.math", "checked_mul", "Pure", false),
    StdFnSig::new("std.math", "checked_div", "Pure", false),
    StdFnSig::new("std.math", "sqrt", "Pure", false),
    // 4. std.decimal
    StdFnSig::new("std.decimal", "from_minor", "Pure", false),
    StdFnSig::new("std.decimal", "add", "Pure", false),
    StdFnSig::new("std.decimal", "sub", "Pure", false),
    StdFnSig::new("std.decimal", "mul", "Pure", false),
    StdFnSig::new("std.decimal", "div", "Pure", false),
    StdFnSig::new("std.decimal", "quantize", "Pure", false),
    StdFnSig::new("std.decimal", "round_half_even", "Pure", false),
    // 5. std.units
    StdFnSig::new("std.units", "convert", "Pure", false),
    StdFnSig::new("std.units", "scale", "Pure", false),
    StdFnSig::new("std.units", "add_same", "Pure", false),
    StdFnSig::new("std.units", "compare", "Pure", false),
    // 6. std.text
    StdFnSig::new("std.text", "len_bytes", "Pure", false),
    StdFnSig::new("std.text", "slice_bytes", "Pure", false),
    StdFnSig::new("std.text", "concat", "Pure", false),
    StdFnSig::new("std.text", "trim", "Pure", false),
    StdFnSig::new("std.text", "split", "Pure", false),
    StdFnSig::new("std.text", "contains", "Pure", false),
    StdFnSig::new("std.text", "to_utf8", "Pure", false),
    // 7. std.bytes
    StdFnSig::new("std.bytes", "len", "Pure", false),
    StdFnSig::new("std.bytes", "slice", "Pure", false),
    StdFnSig::new("std.bytes", "concat", "Pure", false),
    StdFnSig::new("std.bytes", "eq_const_time", "Pure", false),
    StdFnSig::new("std.bytes", "to_hex", "Pure", false),
    StdFnSig::new("std.bytes", "from_hex", "Pure", false),
    // 8. std.simd
    StdFnSig::new("std.simd", "splat_i64x4", "Pure", false),
    StdFnSig::new("std.simd", "add_i64x4", "Pure", false),
    StdFnSig::new("std.simd", "mul_i64x4", "Pure", false),
    StdFnSig::new("std.simd", "reduce_sum_i64x4", "Pure", false),
    StdFnSig::new("std.simd", "lane_select", "Pure", false),
    // 9. std.sync
    StdFnSig::new("std.sync", "mutex_new", "Pure", false),
    StdFnSig::new("std.sync", "mutex_lock", "Sync", false),
    StdFnSig::new("std.sync", "channel_send", "Sync", false),
    StdFnSig::new("std.sync", "channel_recv", "Sync", false),
    StdFnSig::new("std.sync", "atomic_load", "Sync", false),
    StdFnSig::new("std.sync", "atomic_cas", "Sync", false),
    // 10. std.task
    StdFnSig::new("std.task", "spawn", "Task", false),
    StdFnSig::new("std.task", "join", "Task", false),
    StdFnSig::new("std.task", "select", "Task", false),
    StdFnSig::new("std.task", "yield_now", "Task", false),
    StdFnSig::new("std.task", "cancel", "Task", false),
    // 11. std.stream
    StdFnSig::new("std.stream", "from_iter", "Pure", false),
    StdFnSig::new("std.stream", "map", "Pure", false),
    StdFnSig::new("std.stream", "filter", "Pure", false),
    StdFnSig::new("std.stream", "next", "Stream", false),
    StdFnSig::new("std.stream", "collect", "Stream", false),
    // 12. std.time
    StdFnSig::new("std.time", "now_utc", "Clock", false),
    StdFnSig::new("std.time", "mono_now", "Clock", false),
    StdFnSig::new("std.time", "sleep", "Clock", false),
    StdFnSig::new("std.time", "duration_from_millis", "Pure", false),
    StdFnSig::new("std.time", "time_delta", "Pure", false),
    // 13. std.cron
    StdFnSig::new("std.cron", "parse_expr", "Pure", false),
    StdFnSig::new("std.cron", "next_fire", "Clock", false),
    StdFnSig::new("std.cron", "schedule", "Durable", false),
    StdFnSig::new("std.cron", "cancel_job", "Durable", false),
    // 14. std.cps
    StdFnSig::new("std.cps", "suspend", "Cps", false),
    StdFnSig::new("std.cps", "resume", "Cps", false),
    StdFnSig::new("std.cps", "checkpoint", "Durable", false),
    StdFnSig::new("std.cps", "abort_cont", "Cps", false),
    // 15. std.saga
    StdFnSig::new("std.saga", "begin", "Saga", false),
    StdFnSig::new("std.saga", "step", "Saga", false),
    StdFnSig::new("std.saga", "compensate", "Saga", false),
    StdFnSig::new("std.saga", "commit_saga", "Saga", false),
    StdFnSig::new("std.saga", "abort_saga", "Saga", false),
    // 16. std.codec
    StdFnSig::new("std.codec", "json_encode", "Pure", false),
    StdFnSig::new("std.codec", "json_decode", "Pure", true),
    StdFnSig::new("std.codec", "cbor_encode", "Pure", false),
    StdFnSig::new("std.codec", "cbor_decode", "Pure", true),
    // 17. std.db
    StdFnSig::new("std.db", "query", "Db", false),
    StdFnSig::new("std.db", "query_one", "Db", false),
    StdFnSig::new("std.db", "begin_tx", "Db", false),
    StdFnSig::new("std.db", "execute", "Db.Tx", false),
    StdFnSig::new("std.db", "commit", "Db.Tx", false),
    StdFnSig::new("std.db", "rollback", "Db.Tx", false),
    // 18. std.events
    StdFnSig::new("std.events", "publish", "Events", false),
    StdFnSig::new("std.events", "subscribe", "Events", true),
    StdFnSig::new("std.events", "ack", "Events", false),
    StdFnSig::new("std.events", "replay", "Events", false),
    // 19. std.search
    StdFnSig::new("std.search", "query", "Search", false),
    StdFnSig::new("std.search", "index_doc", "Search.Write", false),
    StdFnSig::new("std.search", "delete_doc", "Search.Write", false),
    // 20. std.analytics
    StdFnSig::new("std.analytics", "query_agg", "Analytics", false),
    StdFnSig::new("std.analytics", "emit_fact", "Analytics.Write", false),
    StdFnSig::new("std.analytics", "window_rollup", "Analytics", false),
    // 21. std.cdc
    StdFnSig::new("std.cdc", "tail_wal", "Cdc", true),
    StdFnSig::new("std.cdc", "checkpoint_lsn", "Cdc", false),
    StdFnSig::new("std.cdc", "apply_change", "Db.Tx", false),
    // 22. std.reconcile
    StdFnSig::new("std.reconcile", "diff_ledgers", "Pure", false),
    StdFnSig::new("std.reconcile", "run_cycle", "Reconcile", false),
    StdFnSig::new("std.reconcile", "record_break", "Reconcile", false),
    // 23. std.net
    StdFnSig::new("std.net", "tcp_connect", "Net", false),
    StdFnSig::new("std.net", "tcp_read", "Net", true),
    StdFnSig::new("std.net", "tcp_write", "Net", false),
    StdFnSig::new("std.net", "dns_resolve", "Net", true),
    // 24. std.http
    StdFnSig::new("std.http", "get", "Http", true),
    StdFnSig::new("std.http", "post", "Http", true),
    StdFnSig::new("std.http", "put", "Http", true),
    StdFnSig::new("std.http", "delete", "Http", true),
    StdFnSig::new("std.http", "read_body", "Http", true),
    StdFnSig::new("std.http", "send_response", "Http", false),
    // 25. std.auth
    StdFnSig::new("std.auth", "verify_jwt", "Auth", false),
    StdFnSig::new("std.auth", "issue_token", "Auth.Issue", false),
    StdFnSig::new("std.auth", "check_capability", "Auth", false),
    StdFnSig::new("std.auth", "parse_bearer", "Pure", true),
    // 26. std.crypto
    StdFnSig::new("std.crypto", "blake3_hash", "Pure", false),
    StdFnSig::new("std.crypto", "hmac_sha256", "Pure", false),
    StdFnSig::new("std.crypto", "ct_eq", "Pure", false),
    StdFnSig::new("std.crypto", "ct_select", "Pure", false),
    StdFnSig::new("std.crypto", "aead_encrypt", "Crypto", false),
    StdFnSig::new("std.crypto", "aead_decrypt", "Crypto", true),
    StdFnSig::new("std.crypto", "random_bytes", "Rand", false),
    StdFnSig::new("std.crypto", "ed25519_verify", "Pure", false),
    StdFnSig::new("std.crypto", "ed25519_sign", "Crypto.Key", false),
    // 27. std.observe
    StdFnSig::new("std.observe", "log_info", "Observe", false),
    StdFnSig::new("std.observe", "log_warn", "Observe", false),
    StdFnSig::new("std.observe", "log_error", "Observe", false),
    StdFnSig::new("std.observe", "span_enter", "Observe", false),
    StdFnSig::new("std.observe", "metric_inc", "Observe", false),
    StdFnSig::new("std.observe", "metric_observe", "Observe", false),
    // 28. std.env
    StdFnSig::new("std.env", "var", "Env", true),
    StdFnSig::new("std.env", "args", "Env", true),
    StdFnSig::new("std.env", "secret", "Env.Secret", false),
    // 29. std.ai
    StdFnSig::new("std.ai", "propose", "Ai", true),
    StdFnSig::new("std.ai", "embed", "Ai", true),
    StdFnSig::new("std.ai", "classify", "Ai", true),
    StdFnSig::new("std.ai", "tool_call", "Ai", true),
    // 30. std.ui
    StdFnSig::new("std.ui", "render", "Ui", false),
    StdFnSig::new("std.ui", "mount", "Ui", false),
    StdFnSig::new("std.ui", "dispatch_event", "Ui", true),
    StdFnSig::new("std.ui", "read_input", "Ui", true),
    // Helper: std.ffi
    StdFnSig::new("std.ffi", "call_host", "Ffi", true),
    StdFnSig::new("std.ffi", "marshal_bytes", "Ffi", true),
    StdFnSig::new("std.ffi", "unmarshal_bytes", "Ffi", true),
    StdFnSig::new("std.ffi", "wasm_import", "Ffi", true),
    // Helper: std.test
    StdFnSig::new("std.test", "assert_eq", "Test", false),
    StdFnSig::new("std.test", "assert_true", "Test", false),
    StdFnSig::new("std.test", "chaos_seed", "Test.Dst", false),
    StdFnSig::new("std.test", "simulate", "Test.Dst", false),
    StdFnSig::new("std.test", "fuzz_bytes", "Test", true),
    // Core kernel: std.core
    StdFnSig::new("std.core", "compare_int", "Pure", false),
    StdFnSig::new("std.core", "is_some", "Pure", false),
    StdFnSig::new("std.core", "option_unwrap_or", "Pure", false),
    StdFnSig::new("std.core", "is_ok", "Pure", false),
    StdFnSig::new("std.core", "result_unwrap_or", "Pure", false),
    StdFnSig::new("std.core", "outcome_rank", "Pure", false),
    StdFnSig::new("std.core", "join_outcome_rank", "Pure", false),
    StdFnSig::new("std.core", "clamp_int", "Pure", false),
    StdFnSig::new("std.core", "check_index", "Pure", false),
    // Core kernel: std.security
    StdFnSig::new("std.security", "conf_rank", "Pure", false),
    StdFnSig::new("std.security", "integ_rank", "Pure", false),
    StdFnSig::new("std.security", "join_conf", "Pure", false),
    StdFnSig::new("std.security", "join_integ", "Pure", false),
    StdFnSig::new("std.security", "check_flow_non_interference", "Pure", false),
    StdFnSig::new("std.security", "wrap_secret", "Pure", false),
    StdFnSig::new("std.security", "wrap_untrusted", "Pure", true),
    StdFnSig::new("std.security", "endorse_verified", "Pure", false),
    StdFnSig::new("std.security", "validate_principal_clearance", "Pure", false),
    StdFnSig::new("std.security", "validate_authz_proof", "Pure", false),
];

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
    CORE_P1_PRELUDE_SYMBOLS.iter().any(|&symbol| symbol == name)
}

/// Returns the deterministic set of zero-keyword bounded iteration combinators.
pub fn deterministic_iter_combinators() -> BTreeSet<&'static str> {
    DETERMINISTIC_ITER_COMBINATORS.iter().copied().collect()
}

/// Returns `true` if `name` is a registered zero-keyword deterministic bounded
/// iteration method combinator (`rev`, `step`, `indexed`, `take`, `filter`, `map`, `fold`).
pub fn is_deterministic_iter_combinator(name: &str) -> bool {
    DETERMINISTIC_ITER_COMBINATORS
        .iter()
        .any(|&combinator| combinator == name)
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

/// Looks up the static Layer-2 signature for `module::name`.
pub fn lookup_std_fn(module: &str, name: &str) -> Option<StdFnSig> {
    std_fn_registry_by_module()
        .get(module)
        .and_then(|fns| fns.get(name).copied())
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

/// `ADR-073` `EB-3` phased engineering cutline tier for `std.*` modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Eb3StdTier {
    /// `v0.1` 5-Target Vertical Spine: minimal core pure and testing modules required
    /// to close the end-to-end vertical compiler/VM/check/build/run spine.
    V01VerticalSpine,
    /// `v0.5` Production Core: Zone A/B/C isolation, I/O ports, persistence,
    /// networking, observability, and deterministic simulation modules.
    V05ProductionCore,
    /// `v1.0` Full Ecosystem: advanced distributed, analytics, AI, and Pass-5 UI modules.
    V10FullEcosystem,
}

/// Classifies a `std.*` module path into its `ADR-073` `EB-3` phased engineering cutline tier.
pub fn classify_std_module_tier(module_name: &str) -> Eb3StdTier {
    match module_name {
        "std.prelude"
        | "std.core"
        | "std.mem"
        | "std.collections"
        | "std.math"
        | "std.decimal"
        | "std.units"
        | "std.text"
        | "std.bytes"
        | "std.codec"
        | "std.test" => Eb3StdTier::V01VerticalSpine,
        "std.security"
        | "std.sync"
        | "std.task"
        | "std.stream"
        | "std.time"
        | "std.db"
        | "std.net"
        | "std.http"
        | "std.auth"
        | "std.crypto"
        | "std.observe"
        | "std.env"
        | "std.ffi" => Eb3StdTier::V05ProductionCore,
        _ => Eb3StdTier::V10FullEcosystem,
    }
}

/// Compile-time embedded `.gift` source for all 34 canonical, helper, and core kernel
/// `std.*` standard-library modules.
pub fn embedded_std_source(module: &str) -> Option<&'static str> {
    match module {
        "std.ai" => Some(include_str!("../../../../std/ai.gift")),
        "std.analytics" => Some(include_str!("../../../../std/analytics.gift")),
        "std.auth" => Some(include_str!("../../../../std/auth.gift")),
        "std.bytes" => Some(include_str!("../../../../std/bytes.gift")),
        "std.cdc" => Some(include_str!("../../../../std/cdc.gift")),
        "std.codec" => Some(include_str!("../../../../std/codec.gift")),
        "std.collections" => Some(include_str!("../../../../std/collections.gift")),
        "std.core" => Some(include_str!("../../../../std/core.gift")),
        "std.cps" => Some(include_str!("../../../../std/cps.gift")),
        "std.cron" => Some(include_str!("../../../../std/cron.gift")),
        "std.crypto" => Some(include_str!("../../../../std/crypto.gift")),
        "std.db" => Some(include_str!("../../../../std/db.gift")),
        "std.decimal" => Some(include_str!("../../../../std/decimal.gift")),
        "std.env" => Some(include_str!("../../../../std/env.gift")),
        "std.events" => Some(include_str!("../../../../std/events.gift")),
        "std.ffi" => Some(include_str!("../../../../std/ffi.gift")),
        "std.http" => Some(include_str!("../../../../std/http.gift")),
        "std.math" => Some(include_str!("../../../../std/math.gift")),
        "std.mem" => Some(include_str!("../../../../std/mem.gift")),
        "std.net" => Some(include_str!("../../../../std/net.gift")),
        "std.observe" => Some(include_str!("../../../../std/observe.gift")),
        "std.reconcile" => Some(include_str!("../../../../std/reconcile.gift")),
        "std.saga" => Some(include_str!("../../../../std/saga.gift")),
        "std.search" => Some(include_str!("../../../../std/search.gift")),
        "std.security" => Some(include_str!("../../../../std/security.gift")),
        "std.simd" => Some(include_str!("../../../../std/simd.gift")),
        "std.stream" => Some(include_str!("../../../../std/stream.gift")),
        "std.sync" => Some(include_str!("../../../../std/sync.gift")),
        "std.task" => Some(include_str!("../../../../std/task.gift")),
        "std.test" => Some(include_str!("../../../../std/test.gift")),
        "std.text" => Some(include_str!("../../../../std/text.gift")),
        "std.time" => Some(include_str!("../../../../std/time.gift")),
        "std.ui" => Some(include_str!("../../../../std/ui.gift")),
        "std.units" => Some(include_str!("../../../../std/units.gift")),
        _ => None,
    }
}

/// Top-level exported symbols extracted deterministically from an embedded `std/*.gift` module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdModuleExports {
    /// Canonical module path (e.g. `"std.core"`, `"std.security"`, `"std.db"`).
    pub module: String,
    /// Top-level `type` declarations exported by the module.
    pub types: Vec<String>,
    /// Top-level `fn` declarations exported by the module.
    pub fns: Vec<String>,
    /// Top-level `port` declarations exported by the module.
    pub ports: Vec<String>,
    /// Top-level `unit` declarations exported by the module.
    pub units: Vec<String>,
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut escaped = false;
    let mut idx = 0usize;
    while idx < bytes.len() {
        let b = bytes[idx];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && idx + 1 < bytes.len() && bytes[idx + 1] == b'/' {
            return &line[..idx];
        }
        idx += 1;
    }
    line
}

fn extract_decl_ident(after_keyword: &str) -> Option<&str> {
    let first = after_keyword.bytes().next()?;
    if !first.is_ascii_whitespace() {
        return None;
    }
    let trimmed = after_keyword.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    while end < bytes.len() {
        let b = bytes[end];
        if b.is_ascii_alphanumeric() || b == b'_' {
            end += 1;
        } else {
            break;
        }
    }
    if end == 0 {
        None
    } else {
        Some(&trimmed[..end])
    }
}

fn update_brace_depth(code: &str, depth: &mut usize) {
    let mut in_str = false;
    let mut escaped = false;
    for ch in code.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else {
            match ch {
                '"' => in_str = true,
                '{' => *depth = depth.saturating_add(1),
                '}' => *depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
}

/// Deterministically scans the compile-time embedded `std/*.gift` source for top-level
/// `type`, `fn`, `port`, and `unit` declarations.
pub fn extract_std_exports(module: &str) -> Option<StdModuleExports> {
    let source = embedded_std_source(module)?;
    let mut types = Vec::new();
    let mut fns = Vec::new();
    let mut ports = Vec::new();
    let mut units = Vec::new();

    let mut seen_types: BTreeSet<String> = BTreeSet::new();
    let mut seen_fns: BTreeSet<String> = BTreeSet::new();
    let mut seen_ports: BTreeSet<String> = BTreeSet::new();
    let mut seen_units: BTreeSet<String> = BTreeSet::new();

    let mut brace_depth = 0usize;
    for raw_line in source.lines() {
        let code = strip_line_comment(raw_line);
        if brace_depth == 0 {
            let trimmed = code.trim();
            if let Some(rest) = trimmed.strip_prefix("type") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_types.insert(owned.clone()) {
                        types.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("fn") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_fns.insert(owned.clone()) {
                        fns.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("port") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_ports.insert(owned.clone()) {
                        ports.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("unit") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_units.insert(owned.clone()) {
                        units.push(owned);
                    }
                }
            }
        }
        update_brace_depth(code, &mut brace_depth);
    }

    Some(StdModuleExports {
        module: module.to_string(),
        types,
        fns,
        ports,
        units,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_all_34_std_modules() {
        let catalog = std_module_catalog();
        assert_eq!(CANONICAL_STD_MODULES.len(), 30);
        assert_eq!(HELPER_STD_MODULES.len(), 2);
        assert_eq!(CORE_KERNEL_STD_MODULES.len(), 2);
        assert_eq!(catalog.len(), 34);

        for module in CANONICAL_STD_MODULES {
            assert!(
                catalog.contains(module),
                "missing canonical module: {module}"
            );
        }
        assert!(catalog.contains("std.ffi"));
        assert!(catalog.contains("std.test"));
        assert!(catalog.contains("std.core"));
        assert!(catalog.contains("std.security"));
    }

    #[test]
    fn std_core_and_std_security_resolve_in_catalog_and_registry() {
        let catalog = std_module_catalog();
        assert!(
            catalog.contains("std.core"),
            "std.core must be in std_module_catalog() to avoid E-MOD-UNKNOWN-STD"
        );
        assert!(
            catalog.contains("std.security"),
            "std.security must be in std_module_catalog() to avoid E-MOD-UNKNOWN-STD"
        );

        let core_fns = module_functions("std.core");
        assert!(!core_fns.is_empty(), "std.core must expose registered signatures");
        let clamp_int = lookup_std_fn("std.core", "clamp_int").expect("std.core::clamp_int");
        assert_eq!(clamp_int.required_effect, "Pure");
        assert!(!clamp_int.returns_untrusted);

        let sec_fns = module_functions("std.security");
        assert!(
            !sec_fns.is_empty(),
            "std.security must expose registered signatures"
        );
        let wrap_untrusted =
            lookup_std_fn("std.security", "wrap_untrusted").expect("std.security::wrap_untrusted");
        assert_eq!(wrap_untrusted.required_effect, "Pure");
        assert!(wrap_untrusted.returns_untrusted);

        let flow_check = lookup_std_fn("std.security", "check_flow_non_interference")
            .expect("std.security::check_flow_non_interference");
        assert_eq!(flow_check.required_effect, "Pure");
        assert!(!flow_check.returns_untrusted);

        assert_eq!(
            classify_std_module_tier("std.core"),
            Eb3StdTier::V01VerticalSpine
        );
        assert_eq!(
            classify_std_module_tier("std.security"),
            Eb3StdTier::V05ProductionCore
        );
    }

    #[test]
    fn every_catalog_module_has_registered_signatures() {
        let catalog = std_module_catalog();
        let registry = std_fn_registry();

        // Ensure no duplicate (module, name) entries exist in STD_FN_SIGNATURES.
        assert_eq!(registry.len(), STD_FN_SIGNATURES.len());

        for module in &catalog {
            let fns = module_functions(module);
            assert!(
                !fns.is_empty(),
                "catalog module {module} has no registered StdFnSig entries"
            );
        }

        // Ensure every registered signature belongs to a module in the catalog.
        for ((module, _), sig) in &registry {
            assert!(
                catalog.contains(module),
                "signature {}::{} references unknown module {module}",
                sig.module,
                sig.name
            );
        }
    }

    #[test]
    fn layer2_core_contracts_are_enforced() {
        let ai_propose = lookup_std_fn("std.ai", "propose").expect("std.ai::propose");
        assert_eq!(ai_propose.required_effect, "Ai");
        assert!(ai_propose.returns_untrusted);

        let ffi_call = lookup_std_fn("std.ffi", "call_host").expect("std.ffi::call_host");
        assert_eq!(ffi_call.required_effect, "Ffi");
        assert!(ffi_call.returns_untrusted);

        let db_query = lookup_std_fn("std.db", "query").expect("std.db::query");
        assert_eq!(db_query.required_effect, "Db");
        assert!(!db_query.returns_untrusted);

        let db_commit = lookup_std_fn("std.db", "commit").expect("std.db::commit");
        assert_eq!(db_commit.required_effect, "Db.Tx");
        assert!(!db_commit.returns_untrusted);

        let json_decode =
            lookup_std_fn("std.codec", "json_decode").expect("std.codec::json_decode");
        assert_eq!(json_decode.required_effect, "Pure");
        assert!(json_decode.returns_untrusted);

        let http_get = lookup_std_fn("std.http", "get").expect("std.http::get");
        assert_eq!(http_get.required_effect, "Http");
        assert!(http_get.returns_untrusted);

        let time_now = lookup_std_fn("std.time", "now_utc").expect("std.time::now_utc");
        assert_eq!(time_now.required_effect, "Clock");
        assert!(!time_now.returns_untrusted);

        assert!(lookup_std_fn("std.unknown", "missing").is_none());
        assert!(lookup_std_fn("std.db", "nonexistent").is_none());
    }

    #[test]
    fn prelude_excludes_ambient_authority_effects() {
        assert!(is_prelude_symbol("Int"));
        assert!(is_prelude_symbol("Text"));
        assert!(is_prelude_symbol("Untrusted"));
        assert!(is_prelude_symbol("ScaledI64"));

        assert!(!is_prelude_symbol("Db"));
        assert!(!is_prelude_symbol("Http"));
        assert!(!is_prelude_symbol("Ai"));
        assert!(!is_prelude_symbol("Ffi"));
        assert!(!is_prelude_symbol("Clock"));
    }

    #[test]
    fn core_p1_prelude_symbols_are_complete_unique_and_pure() {
        let symbols = core_p1_prelude_symbols();
        assert_eq!(CORE_P1_PRELUDE_SYMBOLS.len(), 9);
        assert_eq!(symbols.len(), CORE_P1_PRELUDE_SYMBOLS.len());

        for expected in [
            "Untrusted",
            "Outcome",
            "Option",
            "Result",
            "Decimal",
            "HalfEven",
            "Text",
            "Bytes",
            "Unit",
        ] {
            assert!(
                is_core_prelude_symbol(expected),
                "missing core P1 prelude symbol: {expected}"
            );
            assert!(symbols.contains(expected));
        }

        let owned = String::from("Decimal");
        assert!(is_core_prelude_symbol(&owned));

        for rejected in ["Db", "Http", "Ai", "Ffi", "Clock", "decimal", "HashMap", ""] {
            assert!(
                !is_core_prelude_symbol(rejected),
                "unexpected core P1 prelude symbol accepted: {rejected}"
            );
        }
    }

    #[test]
    fn deterministic_iter_combinators_cover_zero_keyword_methods() {
        let combinators = deterministic_iter_combinators();
        assert_eq!(DETERMINISTIC_ITER_COMBINATORS.len(), 7);
        assert_eq!(combinators.len(), DETERMINISTIC_ITER_COMBINATORS.len());

        for expected in ["rev", "step", "indexed", "take", "filter", "map", "fold"] {
            assert!(
                is_deterministic_iter_combinator(expected),
                "missing deterministic iter combinator: {expected}"
            );
            assert!(combinators.contains(expected));
        }

        let owned = String::from("indexed");
        assert!(is_deterministic_iter_combinator(&owned));

        for rejected in [
            "while",
            "loop",
            "par_iter",
            "unbounded",
            "for_each",
            "REV",
            ".rev",
            "",
        ] {
            assert!(
                !is_deterministic_iter_combinator(rejected),
                "unexpected iter combinator accepted: {rejected}"
            );
        }
    }

    #[test]
    fn eb3_std_tier_classification_partitions_catalog() {
        assert_eq!(
            classify_std_module_tier("std.collections"),
            Eb3StdTier::V01VerticalSpine
        );
        assert_eq!(
            classify_std_module_tier("std.decimal"),
            Eb3StdTier::V01VerticalSpine
        );
        assert_eq!(
            classify_std_module_tier("std.db"),
            Eb3StdTier::V05ProductionCore
        );
        assert_eq!(
            classify_std_module_tier("std.ffi"),
            Eb3StdTier::V05ProductionCore
        );
        assert_eq!(
            classify_std_module_tier("std.ai"),
            Eb3StdTier::V10FullEcosystem
        );
        assert_eq!(
            classify_std_module_tier("std.ui"),
            Eb3StdTier::V10FullEcosystem
        );

        let catalog = std_module_catalog();
        let mut v01 = 0usize;
        let mut v05 = 0usize;
        let mut v10 = 0usize;
        for module in &catalog {
            match classify_std_module_tier(module) {
                Eb3StdTier::V01VerticalSpine => v01 += 1,
                Eb3StdTier::V05ProductionCore => v05 += 1,
                Eb3StdTier::V10FullEcosystem => v10 += 1,
            }
        }
        assert!(v01 > 0 && v05 > 0 && v10 > 0);
        assert_eq!(v01 + v05 + v10, catalog.len());
    }

    #[test]
    fn embedded_std_source_loads_all_34_catalog_modules_non_empty() {
        let catalog = std_module_catalog();
        assert_eq!(catalog.len(), 34);
        for module in &catalog {
            let source = embedded_std_source(module)
                .unwrap_or_else(|| panic!("missing embedded std source for {module}"));
            assert!(
                !source.trim().is_empty(),
                "embedded std source for {module} must be non-empty"
            );
        }
        assert!(embedded_std_source("std.nonexistent").is_none());
        assert!(embedded_std_source("core").is_none());
        assert!(embedded_std_source("").is_none());
    }

    #[test]
    fn extract_std_exports_resolves_std_core_symbols() {
        let exports = extract_std_exports("std.core").expect("std.core exports");
        assert_eq!(exports.module, "std.core");
        assert!(exports.ports.is_empty());
        assert!(exports.units.is_empty());

        for expected_type in [
            "Ordering",
            "Option",
            "Result",
            "Outcome",
            "CoreError",
            "BoundedSlice",
            "BoundedCursor",
        ] {
            assert!(
                exports.types.iter().any(|name| name == expected_type),
                "missing std.core type: {expected_type}"
            );
        }

        for expected_fn in [
            "compare_int",
            "is_some",
            "option_unwrap_or",
            "is_ok",
            "result_unwrap_or",
            "outcome_rank",
            "join_outcome_rank",
            "clamp_int",
            "check_index",
        ] {
            assert!(
                exports.fns.iter().any(|name| name == expected_fn),
                "missing std.core fn: {expected_fn}"
            );
        }

        // Methods inside `type BoundedSlice` must not leak as top-level module functions.
        assert!(!exports.fns.iter().any(|name| name == "is_empty"));
        assert!(!exports.fns.iter().any(|name| name == "remaining_capacity"));
    }

    #[test]
    fn extract_std_exports_resolves_std_security_symbols() {
        let exports = extract_std_exports("std.security").expect("std.security exports");
        assert_eq!(exports.module, "std.security");

        for expected_type in [
            "ConfLevel",
            "IntegLevel",
            "SecurityError",
            "Qual",
            "Secret",
            "Untrusted",
            "Verified",
            "Principal",
            "AuthzProof",
            "InformationFlowGuard",
        ] {
            assert!(
                exports.types.iter().any(|name| name == expected_type),
                "missing std.security type: {expected_type}"
            );
        }

        for expected_fn in [
            "conf_rank",
            "integ_rank",
            "join_conf",
            "join_integ",
            "check_flow_non_interference",
            "wrap_secret",
            "wrap_untrusted",
            "endorse_verified",
            "validate_principal_clearance",
            "validate_authz_proof",
        ] {
            assert!(
                exports.fns.iter().any(|name| name == expected_fn),
                "missing std.security fn: {expected_fn}"
            );
        }
    }

    #[test]
    fn extract_std_exports_resolves_ports_and_units() {
        let db = extract_std_exports("std.db").expect("std.db exports");
        assert!(db.ports.iter().any(|name| name == "Db"));
        assert!(db.types.iter().any(|name| name == "TenantContext"));
        assert!(db.fns.iter().any(|name| name == "commit_serializable_idempotent"));

        let http = extract_std_exports("std.http").expect("std.http exports");
        assert!(http.ports.iter().any(|name| name == "HttpTransport"));
        assert!(http.types.iter().any(|name| name == "HttpRequest"));
        assert!(http.fns.iter().any(|name| name == "send_idempotent_request"));

        let units = extract_std_exports("std.units").expect("std.units exports");
        for expected_unit in [
            "Meter",
            "Second",
            "Millis",
            "BasisPoints",
            "Cents",
            "Speed",
            "MillisRate",
        ] {
            assert!(
                units.units.iter().any(|name| name == expected_unit),
                "missing std.units unit: {expected_unit}"
            );
        }
    }

    #[test]
    fn extract_std_exports_is_deterministic_across_all_34_modules() {
        let catalog = std_module_catalog();
        assert_eq!(catalog.len(), 34);
        for module in &catalog {
            let first = extract_std_exports(module)
                .unwrap_or_else(|| panic!("failed to extract exports for {module}"));
            let second = extract_std_exports(module)
                .unwrap_or_else(|| panic!("failed second extraction for {module}"));
            assert_eq!(first, second, "non-deterministic extraction for {module}");
            let total = first.types.len() + first.fns.len() + first.ports.len() + first.units.len();
            assert!(
                total > 0,
                "module {module} must export at least one real symbol"
            );
        }
        assert!(extract_std_exports("std.unknown").is_none());
    }
}
