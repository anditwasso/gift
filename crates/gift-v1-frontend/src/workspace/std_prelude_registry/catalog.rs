// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

//! Canonical `std.*` module catalogs, auto-imported `std.prelude` symbol sets,
//! deterministic bounded iteration combinators, and `ADR-073` `EB-3` tier classification.

use serde::Serialize;

/// The 35 canonical `std.*` modules frozen for Gift v1.0 (sorted cleanly).
pub const CANONICAL_STD_MODULES: [&str; 35] = [
    "std.ai",
    "std.analytics",
    "std.auth",
    "std.bytes",
    "std.cdc",
    "std.codec",
    "std.collections",
    "std.cps",
    "std.cron",
    "std.crypto",
    "std.db",
    "std.decimal",
    "std.env",
    "std.events",
    "std.http",
    "std.json",
    "std.math",
    "std.mem",
    "std.net",
    "std.observe",
    "std.path",
    "std.process",
    "std.rand",
    "std.reconcile",
    "std.regex",
    "std.saga",
    "std.search",
    "std.simd",
    "std.stream",
    "std.sync",
    "std.task",
    "std.text",
    "std.time",
    "std.ui",
    "std.units",
];

/// Helper `std.*` modules registered alongside the 30 canonical modules
/// (`std.ffi`, `std.test`, `std.console`, `std.fs`).
pub const HELPER_STD_MODULES: [&str; 20] = [
    "std.ffi",
    "std.test",
    "std.console",
    "std.fs",
    "std.rational",
    "std.interval",
    "std.money",
    "std.uuid",
    "std.uri",
    "std.encoding",
    "std.semver",
    "std.problem",
    "std.datetime",
    "std.ulid",
    "std.csv",
    "std.json_patch",
    "std.trace",
    "std.cloudevents",
    "std.http_link",
    "std.unicode_guard",
];

/// Core kernel `std.*` modules registered alongside the 35 canonical and 4 helper modules
/// to achieve 42/42 1:1 parity with `std/*.gift` on disk.
pub const CORE_KERNEL_STD_MODULES: [&str; 3] = ["std.core", "std.security", "std.float"];

/// Minimal auto-imported `std.prelude` types, constructors, and coherent effects.
///
/// Scoped authority effects (`Db`, `Http`, `Clock`, `Ai`, `Ffi`, etc.) are intentionally
/// excluded and require explicit `bind std.*` imports.
pub const STD_PRELUDE_SYMBOLS: [&str; 38] = [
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
    "Process",
    "Entropy",
    "JsonKind",
];

/// Canonical P1 core auto-imported prelude symbols available in every `.gift`
/// source file without repetitive top-of-file `bind` import boilerplate.
///
/// Scoped authority effects (`Db`, `Http`, `Clock`, `Ai`, `Ffi`, etc.) remain
/// strictly excluded and require explicit capability imports.
pub const CORE_P1_PRELUDE_SYMBOLS: [&str; 13] = [
    "Untrusted",
    "Outcome",
    "Outcome4",
    "Option",
    "Result",
    "Decimal",
    "HalfEven",
    "TotalF64",
    "Text",
    "Bytes",
    "Unit",
    "Console",
    "Fs",
];

/// Zero-keyword deterministic bounded iteration method combinators registered on
/// Gift iterators and ranges:
///
///   `.rev()`
///
///   `.step(n)`
///
///   `.indexed()`
///
///   `.take(n)`
///
///   `.filter(...)`
///
///   `.map(...)`
///
///   `.fold(...)`
pub const DETERMINISTIC_ITER_COMBINATORS: [&str; 7] =
    ["rev", "step", "indexed", "take", "filter", "map", "fold"];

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
        "std.prelude" | "std.core" | "std.mem" | "std.collections" | "std.math" | "std.decimal"
        | "std.float" | "std.units" | "std.text" | "std.bytes" | "std.codec" | "std.test"
        | "std.path" | "std.regex" | "std.json" | "std.rational" | "std.interval" | "std.money"
        | "std.uuid" | "std.uri" | "std.encoding" | "std.semver" | "std.problem"
        | "std.datetime" | "std.ulid" | "std.csv" | "std.json_patch" | "std.trace"
        | "std.cloudevents" | "std.http_link" | "std.unicode_guard" => Eb3StdTier::V01VerticalSpine,
        "std.security" | "std.sync" | "std.task" | "std.stream" | "std.time" | "std.db"
        | "std.net" | "std.http" | "std.auth" | "std.crypto" | "std.observe" | "std.env"
        | "std.ffi" | "std.console" | "std.fs" | "std.process" | "std.rand" => {
            Eb3StdTier::V05ProductionCore
        }
        _ => Eb3StdTier::V10FullEcosystem,
    }
}
