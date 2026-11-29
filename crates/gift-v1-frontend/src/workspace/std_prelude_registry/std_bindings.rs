//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Unified 58-Module `StdBindingKind` Execution Binding Table for Gift `std.*`.
//!
//! Maps every canonical `std.*` module (50 existing + 8 Wave 33 world-standard
//! modules) to its deterministic execution tier (`PureGift`, `RustCrateIntrinsic`,
//! or `HostPort`), owning Rust backing crate, and explicit Deno-style CLI
//! capability flag for Zone C host-port modules.

use serde::Serialize;

/// Execution binding tier for a Gift `std.*` standard-library module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum StdBindingKind {
    /// Executed purely from `.gift` source with zero host authority.
    PureGift,
    /// Lowered directly to a deterministic, pure-safe Rust workspace crate intrinsic.
    RustCrateIntrinsic,
    /// Crosses a Zone C `port` boundary and requires an explicit runtime capability flag.
    HostPort,
}

/// Static execution binding record for a single `std.*` module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdModuleBinding {
    /// Canonical module path (e.g. `"std.json"`, `"std.fs"`, `"std.cloudevents"`).
    pub module: &'static str,
    /// Execution binding tier.
    pub kind: StdBindingKind,
    /// Backing workspace crate or pure-Gift runtime identifier.
    pub backing_crate: &'static str,
    /// Explicit CLI capability flag required for `HostPort` modules (`None` for pure/intrinsic).
    pub capability_flag: Option<&'static str>,
}

/// Strictly sorted 58-module execution binding table covering all 50 existing
/// `std/*.gift` modules plus the 8 Wave 33 world-standard modules:
/// `std.datetime`, `std.ulid`, `std.csv`, `std.json_patch`, `std.trace`,
/// `std.cloudevents`, `std.http_link`, and `std.unicode_guard`.
pub const STD_MODULE_BINDINGS: &[StdModuleBinding] = &[
    StdModuleBinding {
        module: "std.ai",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.analytics",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.auth",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-security",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.bytes",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.cdc",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-runtime-ledger",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.cloudevents",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.codec",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.collections",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.console",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-console"),
    },
    StdModuleBinding {
        module: "std.core",
        kind: StdBindingKind::PureGift,
        backing_crate: "gift-std-pure",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.cps",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.cron",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-clock"),
    },
    StdModuleBinding {
        module: "std.crypto",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-security",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.csv",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.datetime",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.db",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-runtime-ledger",
        capability_flag: Some("--allow-db"),
    },
    StdModuleBinding {
        module: "std.decimal",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-numerics",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.encoding",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.env",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-env"),
    },
    StdModuleBinding {
        module: "std.events",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-runtime-ledger",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.ffi",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-security",
        capability_flag: Some("--allow-ffi"),
    },
    StdModuleBinding {
        module: "std.float",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-numerics",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.fs",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-fs"),
    },
    StdModuleBinding {
        module: "std.http",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.http_link",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.interval",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-numerics",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.json",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.json_patch",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.math",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-numerics",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.mem",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.money",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-numerics",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.net",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.observe",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-ops",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.path",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.problem",
        kind: StdBindingKind::PureGift,
        backing_crate: "gift-std-pure",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.process",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-run"),
    },
    StdModuleBinding {
        module: "std.rand",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-security",
        capability_flag: Some("--allow-entropy"),
    },
    StdModuleBinding {
        module: "std.rational",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-numerics",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.reconcile",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.regex",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.saga",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.search",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.security",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-security",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.semver",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.simd",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.stream",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-runtime-ledger",
        capability_flag: Some("--allow-net"),
    },
    StdModuleBinding {
        module: "std.sync",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-runtime-ledger",
        capability_flag: Some("--allow-sync"),
    },
    StdModuleBinding {
        module: "std.task",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-runtime-ledger",
        capability_flag: Some("--allow-task"),
    },
    StdModuleBinding {
        module: "std.test",
        kind: StdBindingKind::PureGift,
        backing_crate: "gift-std-pure",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.text",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-runtime-ledger",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.time",
        kind: StdBindingKind::HostPort,
        backing_crate: "gift-ops",
        capability_flag: Some("--allow-clock"),
    },
    StdModuleBinding {
        module: "std.trace",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.ui",
        kind: StdBindingKind::PureGift,
        backing_crate: "gift-std-pure",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.ulid",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.unicode_guard",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-security",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.units",
        kind: StdBindingKind::PureGift,
        backing_crate: "gift-std-pure",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.uri",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
    StdModuleBinding {
        module: "std.uuid",
        kind: StdBindingKind::RustCrateIntrinsic,
        backing_crate: "gift-codec",
        capability_flag: None,
    },
];

/// Looks up the execution binding record for `module` in `O(log N)` deterministic time.
#[must_use]
pub fn lookup_std_binding(module: &str) -> Option<&'static StdModuleBinding> {
    STD_MODULE_BINDINGS
        .binary_search_by_key(&module, |entry| entry.module)
        .ok()
        .and_then(|idx| STD_MODULE_BINDINGS.get(idx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn std_module_bindings_covers_58_unique_sorted_modules() {
        assert_eq!(STD_MODULE_BINDINGS.len(), 58);

        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for entry in STD_MODULE_BINDINGS {
            assert!(
                entry.module.starts_with("std."),
                "module `{}` must start with `std.`",
                entry.module
            );
            assert!(
                !entry.backing_crate.is_empty(),
                "backing_crate for `{}` must be non-empty",
                entry.module
            );
            assert!(
                seen.insert(entry.module),
                "duplicate std binding entry for `{}`",
                entry.module
            );
            assert_eq!(
                lookup_std_binding(entry.module),
                Some(entry),
                "binary_search lookup must resolve `{}`",
                entry.module
            );
        }
        assert_eq!(seen.len(), 58);

        // Verify strict lexicographical sort order required by binary_search_by_key.
        for pair in STD_MODULE_BINDINGS.windows(2) {
            if let [prev, next] = pair {
                assert!(
                    prev.module < next.module,
                    "STD_MODULE_BINDINGS must be strictly sorted: `{}` < `{}`",
                    prev.module,
                    next.module
                );
            }
        }
    }

    #[test]
    fn host_port_modules_have_valid_capability_flags_and_wave33_modules_present() {
        for entry in STD_MODULE_BINDINGS {
            match entry.kind {
                StdBindingKind::HostPort => {
                    let flag = entry.capability_flag.unwrap_or("");
                    assert!(
                        flag.starts_with("--allow-") && flag.len() > "--allow-".len(),
                        "HostPort module `{}` must declare a valid `--allow-*` capability_flag",
                        entry.module
                    );
                }
                StdBindingKind::PureGift | StdBindingKind::RustCrateIntrinsic => {
                    assert!(
                        entry.capability_flag.is_none(),
                        "non-HostPort module `{}` must not declare a capability_flag",
                        entry.module
                    );
                }
            }
        }

        for wave33 in [
            "std.datetime",
            "std.ulid",
            "std.csv",
            "std.json_patch",
            "std.trace",
            "std.cloudevents",
            "std.http_link",
            "std.unicode_guard",
        ] {
            assert!(
                lookup_std_binding(wave33).is_some(),
                "missing Wave 33 module binding `{wave33}`"
            );
        }
        assert!(lookup_std_binding("std.nonexistent").is_none());
    }
}
