// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Embedded 58-module `std.*` runtime registry, 10-industry domain capability
//! descriptors, and fail-closed Deno-style `CapabilityGate`.

use std::collections::BTreeSet;

/// Execution zone classification for standard library modules and domain extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

/// Capability flags enforced by [`CapabilityGate`] at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CapFlag {
    None,
    AllowNet,
    AllowFs,
    AllowEnv,
    AllowClock,
    AllowFfi,
    AllowAi,
    AllowSubproc,
}

/// Metadata descriptor for a shipped `std.*` module in `std/MANIFEST.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StdModuleSpec {
    pub name: &'static str,
    pub path: &'static str,
    pub zone: StdZone,
    pub required_cap: CapFlag,
    pub deterministic_in_dst: bool,
}

/// MECE 10-industry computing domain identifiers (`D01`–`D10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IndustryDomain {
    D01,
    D02,
    D03,
    D04,
    D05,
    D06,
    D07,
    D08,
    D09,
    D10,
}

impl IndustryDomain {
    /// Returns the canonical `"D01"`..`"D10"` identifier for this domain.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::D01 => "D01",
            Self::D02 => "D02",
            Self::D03 => "D03",
            Self::D04 => "D04",
            Self::D05 => "D05",
            Self::D06 => "D06",
            Self::D07 => "D07",
            Self::D08 => "D08",
            Self::D09 => "D09",
            Self::D10 => "D10",
        }
    }

    /// Returns the human-readable domain title from `docs/domains/README.md`.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::D01 => "Finance, Payments, Clearing, Treasury, and Double-Entry Ledgers",
            Self::D02 => "Cloud Backend, SaaS, Distributed Microservices, Search, OLAP & CDC",
            Self::D03 => "Cryptography, Security, LangSec, Post-Quantum & Privacy Compliance",
            Self::D04 => "Embedded, Real-Time, Automotive, Aerospace & Robotics (Safety-Critical)",
            Self::D05 => {
                "E-Commerce, Supply Chain, Logistics, Travel/Booking, ERP & Bitemporal Enterprise"
            }
            Self::D06 => "Scientific Computing, AI/ML Tensor Systems & Streaming Data Engineering",
            Self::D07 => "Game Engines, Real-Time Simulation, Spatial/CAD 3D & Audio/Video DSP",
            Self::D08 => "Healthcare, MedTech, Clinical Safety & Life Sciences",
            Self::D09 => "Telecom, 5G/NFV, High-Speed Networking, OS/eBPF & Storage Engines",
            Self::D10 => {
                "Local-First Collaborative Apps, Reactive UI/Wasm, Mobile/Edge, Media & DevTools"
            }
        }
    }

    /// Parses a domain code string (`"D01"`..`"D10"`) into an [`IndustryDomain`].
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "D01" => Some(Self::D01),
            "D02" => Some(Self::D02),
            "D03" => Some(Self::D03),
            "D04" => Some(Self::D04),
            "D05" => Some(Self::D05),
            "D06" => Some(Self::D06),
            "D07" => Some(Self::D07),
            "D08" => Some(Self::D08),
            "D09" => Some(Self::D09),
            "D10" => Some(Self::D10),
            _ => None,
        }
    }

    /// Returns the primary shipped `std.*` modules used by this domain.
    #[must_use]
    pub const fn primary_std_modules(self) -> &'static [&'static str] {
        match self {
            Self::D01 => &[
                "std.decimal",
                "std.unit",
                "std.outcome4",
                "std.tx",
                "std.outbox",
                "std.reconcile",
            ],
            Self::D02 => &[
                "std.auth",
                "std.outbox",
                "std.cron",
                "std.ratelimit",
                "std.flags",
                "std.observe",
            ],
            Self::D03 => &[
                "std.crypto",
                "std.secret",
                "std.hash",
                "std.bytes",
                "std.tls",
            ],
            Self::D04 => &["std.unit", "std.bounded", "std.ring", "std.mmio", "std.num"],
            Self::D05 => &[
                "std.decimal",
                "std.unit",
                "std.cron",
                "std.outbox",
                "std.tx",
            ],
            Self::D06 => &["std.math", "std.unit", "std.sync", "std.ai", "std.async_io"],
            Self::D07 => &[
                "std.math",
                "std.bounded",
                "std.ring",
                "std.sync",
                "std.wasm",
            ],
            Self::D08 => &[
                "std.unit",
                "std.decimal",
                "std.observe",
                "std.mmio",
                "std.crypto",
            ],
            Self::D09 => &[
                "std.bytes",
                "std.slice",
                "std.async_io",
                "std.net",
                "std.mmio",
            ],
            Self::D10 => &["std.ui", "std.cbor", "std.json", "std.wasm", "std.async_io"],
        }
    }
}

/// Shared zero-keyword cross-domain pure-library extension abstractions (`RFC-004`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SharedLibraryExtension {
    Bitemporal,
    HoldLease,
    Phi,
    Tensor,
    Crdt,
    PageLease,
    SearchAnalyticsCdc,
}

/// Capability and zone descriptor for one of the 7 shared 10-industry library extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedExtensionSpec {
    pub kind: SharedLibraryExtension,
    pub module_name: &'static str,
    pub zone: StdZone,
    pub required_cap: CapFlag,
    pub zero_new_keywords: bool,
    pub zero_wall2_sloc: bool,
    pub domains: &'static [IndustryDomain],
}

/// Descriptor for a zero-keyword cross-domain library abstraction from `RFC-004`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DomainExtensionSpec {
    pub name: &'static str,
    pub module_name: &'static str,
    pub zone: StdZone,
    pub required_cap: CapFlag,
    pub zero_new_keywords: bool,
    pub zero_wall2_sloc: bool,
    pub domains: &'static [&'static str],
}

/// Canonical catalog of all 7 shared pure-library abstractions from `RFC-004`.
pub const DOMAIN_EXTENSION_CATALOG: &[DomainExtensionSpec] = &[
    DomainExtensionSpec {
        name: "Bitemporal<T>",
        module_name: "std.bitemporal",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D01", "D05", "D08"],
    },
    DomainExtensionSpec {
        name: "HoldLease<Q>",
        module_name: "std.hold",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D01", "D05", "D09"],
    },
    DomainExtensionSpec {
        name: "Phi<T, Purpose>",
        module_name: "std.privacy",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D08", "D02", "D03", "D05"],
    },
    DomainExtensionSpec {
        name: "Tensor<T, Shape>",
        module_name: "std.tensor",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D06", "D04", "D07", "D08"],
    },
    DomainExtensionSpec {
        name: "Crdt<S>",
        module_name: "std.crdt",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D10", "D02", "D05", "D09"],
    },
    DomainExtensionSpec {
        name: "PageLease<4096>",
        module_name: "std.storage.page_lease",
        zone: StdZone::ZoneB,
        required_cap: CapFlag::AllowFs,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D09", "D06", "D07", "D10"],
    },
    DomainExtensionSpec {
        name: "SearchAnalyticsCdc",
        module_name: "std.dist.search_analytics_cdc",
        zone: StdZone::ZoneB,
        required_cap: CapFlag::AllowNet,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &["D02", "D01", "D05", "D06", "D08"],
    },
];

/// Looks up a shared `RFC-004` domain extension specification by type name or module name.
#[must_use]
pub fn lookup_domain_extension(name: &str) -> Option<&'static DomainExtensionSpec> {
    DOMAIN_EXTENSION_CATALOG
        .iter()
        .find(|spec| spec.name == name || spec.module_name == name)
}

/// Canonical 7 shared cross-domain library capability descriptors (`+0` keywords, `+0` Wall 2 SLOC).
pub const SHARED_DOMAIN_EXTENSIONS: [SharedExtensionSpec; 7] = [
    SharedExtensionSpec {
        kind: SharedLibraryExtension::Bitemporal,
        module_name: "std.bitemporal",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D01,
            IndustryDomain::D05,
            IndustryDomain::D08,
        ],
    },
    SharedExtensionSpec {
        kind: SharedLibraryExtension::HoldLease,
        module_name: "std.hold",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D01,
            IndustryDomain::D05,
            IndustryDomain::D09,
        ],
    },
    SharedExtensionSpec {
        kind: SharedLibraryExtension::Phi,
        module_name: "std.privacy",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D08,
            IndustryDomain::D02,
            IndustryDomain::D03,
            IndustryDomain::D05,
        ],
    },
    SharedExtensionSpec {
        kind: SharedLibraryExtension::Tensor,
        module_name: "std.tensor",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D06,
            IndustryDomain::D04,
            IndustryDomain::D07,
            IndustryDomain::D08,
        ],
    },
    SharedExtensionSpec {
        kind: SharedLibraryExtension::Crdt,
        module_name: "std.crdt",
        zone: StdZone::ZoneA,
        required_cap: CapFlag::None,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D10,
            IndustryDomain::D02,
            IndustryDomain::D05,
            IndustryDomain::D09,
        ],
    },
    SharedExtensionSpec {
        kind: SharedLibraryExtension::PageLease,
        module_name: "std.storage.page_lease",
        zone: StdZone::ZoneB,
        required_cap: CapFlag::AllowFs,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D09,
            IndustryDomain::D06,
            IndustryDomain::D07,
            IndustryDomain::D10,
        ],
    },
    SharedExtensionSpec {
        kind: SharedLibraryExtension::SearchAnalyticsCdc,
        module_name: "std.dist.search_analytics_cdc",
        zone: StdZone::ZoneB,
        required_cap: CapFlag::AllowNet,
        zero_new_keywords: true,
        zero_wall2_sloc: true,
        domains: &[
            IndustryDomain::D02,
            IndustryDomain::D01,
            IndustryDomain::D05,
            IndustryDomain::D06,
            IndustryDomain::D08,
        ],
    },
];

/// Looks up the descriptor for a shared cross-domain library extension.
#[must_use]
pub fn lookup_shared_extension(kind: SharedLibraryExtension) -> &'static SharedExtensionSpec {
    for spec in &SHARED_DOMAIN_EXTENSIONS {
        if spec.kind == kind {
            return spec;
        }
    }
    &SHARED_DOMAIN_EXTENSIONS[0]
}

/// Returns all shared cross-domain library extensions consumed by `domain`.
#[must_use]
pub fn extensions_for_domain(domain: IndustryDomain) -> Vec<&'static SharedExtensionSpec> {
    SHARED_DOMAIN_EXTENSIONS
        .iter()
        .filter(|spec| spec.domains.contains(&domain))
        .collect()
}

macro_rules! std_catalog {
    ($(($dir:ident, $name:ident, $zone:ident, $cap:ident $(, $det:expr)?)),* $(,)?) => {
        [$(StdModuleSpec {
            name: concat!("std.", stringify!($name)),
            path: concat!("std/", stringify!($dir), "/", stringify!($name), ".gift"),
            zone: StdZone::$zone,
            required_cap: CapFlag::$cap,
            deterministic_in_dst: std_catalog!(@det $($det)?),
        }),*]
    };
    (@det) => { true };
    (@det $det:expr) => { $det };
}

/// Complete 63-module `std.*` catalog aligned with `std/MANIFEST.json`.
pub const STD_MODULES: [StdModuleSpec; 63] = std_catalog![
    // std/core/ (15)
    (core, core, ZoneA, None),
    (core, option, ZoneA, None),
    (core, result, ZoneA, None),
    (core, outcome4, ZoneA, None),
    (core, num, ZoneA, None),
    (core, math, ZoneA, None),
    (core, decimal, ZoneA, None),
    (core, unit, ZoneA, None),
    (core, str, ZoneA, None),
    (core, bytes, ZoneA, None),
    (core, cmp, ZoneA, None),
    (core, hash, ZoneA, None),
    (core, fmt, ZoneA, None),
    (core, slice, ZoneA, None),
    (core, iter, ZoneA, None),
    // std/data/ (14)
    (data, vec, ZoneB, None),
    (data, map, ZoneB, None),
    (data, set, ZoneB, None),
    (data, bounded, ZoneA, None),
    (data, queue, ZoneB, None),
    (data, ring, ZoneA, None),
    (data, json, ZoneB, None),
    (data, cbor, ZoneA, None),
    (data, csv, ZoneB, None),
    (data, uuid, ZoneB, None),
    (data, time, ZoneB, AllowClock),
    (data, duration, ZoneA, None),
    (data, tz, ZoneB, None),
    (data, semver, ZoneA, None),
    // std/sys/ (15)
    (sys, io, ZoneB, AllowFs),
    (sys, fs, ZoneC, AllowFs),
    (sys, path, ZoneB, None),
    (sys, env, ZoneC, AllowEnv),
    (sys, net, ZoneC, AllowNet),
    (sys, http, ZoneC, AllowNet),
    (sys, tls, ZoneC, AllowNet),
    (sys, crypto, ZoneA, None),
    (sys, secret, ZoneA, None),
    (sys, sync, ZoneB, None),
    (sys, async_io, ZoneB, AllowFs),
    (sys, signal, ZoneC, AllowEnv),
    (sys, process, ZoneC, AllowSubproc, false),
    (sys, wasm, ZoneB, None),
    (sys, mmio, ZoneC, AllowFfi, false),
    // std/dist/ (14)
    (dist, sql, ZoneC, AllowNet),
    (dist, tx, ZoneB, AllowNet),
    (dist, events, ZoneB, AllowNet),
    (dist, outbox, ZoneB, AllowNet),
    (dist, auth, ZoneB, AllowNet),
    (dist, cron, ZoneB, AllowClock),
    (dist, cache, ZoneB, AllowNet),
    (dist, ratelimit, ZoneB, AllowClock),
    (dist, flags, ZoneB, AllowEnv),
    (dist, observe, ZoneB, None),
    (dist, reconcile, ZoneB, AllowFs),
    (dist, ai, ZoneC, AllowAi),
    (dist, ui, ZoneB, None),
    (dist, test, ZoneB, None),
    // Phase A cross-domain modules (5)
    (data, bitemporal, ZoneA, None),
    (data, hold, ZoneA, None),
    (sys, privacy, ZoneA, None),
    (math, tensor, ZoneA, None),
    (data, crdt, ZoneA, None),
];

/// Looks up a shipped standard-library module specification by its `std.*` name
/// (accepting both `std.<module>` and category-qualified `std.<cat>.<module>`).
#[must_use]
pub fn lookup_std_module(name: &str) -> Option<&'static StdModuleSpec> {
    if let Some(found) = STD_MODULES.iter().find(|m| m.name == name) {
        return Some(found);
    }
    let rest = name.strip_prefix("std.")?;
    let (cat, mod_short) = rest.split_once('.')?;
    STD_MODULES.iter().find(|m| {
        m.path.strip_prefix("std/").is_some_and(|p| {
            p.strip_prefix(cat)
                .is_some_and(|after| after.starts_with('/'))
        }) && m.name.strip_prefix("std.") == Some(mod_short)
    })
}

/// Fail-closed Deno-style runtime capability gate.
#[derive(Debug, Default, Clone)]
pub struct CapabilityGate {
    granted: BTreeSet<CapFlag>,
    allow_all: bool,
}

impl CapabilityGate {
    /// Creates a fail-closed gate with zero granted external capabilities.
    #[must_use]
    pub fn deny_all() -> Self {
        Self::default()
    }

    /// Creates an unrestricted gate granting all capabilities.
    #[must_use]
    pub fn allow_all() -> Self {
        Self {
            granted: BTreeSet::new(),
            allow_all: true,
        }
    }

    /// Returns `true` if all capabilities are unconditionally granted.
    #[must_use]
    pub const fn is_allow_all(&self) -> bool {
        self.allow_all
    }

    /// Grants `cap` to this gate instance.
    pub fn grant(&mut self, cap: CapFlag) {
        self.granted.insert(cap);
    }

    /// Verifies that `module_name` is a registered `std.*` module and its required capability is granted.
    ///
    /// # Errors
    ///
    /// Returns an error if `module_name` is unknown or its `required_cap` has not been granted.
    pub fn check_module_access(&self, module_name: &str) -> Result<&'static StdModuleSpec, String> {
        let spec = lookup_std_module(module_name)
            .ok_or_else(|| format!("unknown std module: {module_name}"))?;
        if self.allow_all
            || spec.required_cap == CapFlag::None
            || self.granted.contains(&spec.required_cap)
        {
            Ok(spec)
        } else {
            Err(format!(
                "capability denied for `{module_name}`: requires {:?}",
                spec.required_cap
            ))
        }
    }

    /// Verifies that `kind` is permitted under the gate's granted capabilities.
    ///
    /// # Errors
    ///
    /// Returns an error if the extension's `required_cap` has not been granted.
    pub fn check_shared_extension_access(
        &self,
        kind: SharedLibraryExtension,
    ) -> Result<&'static SharedExtensionSpec, String> {
        let spec = lookup_shared_extension(kind);
        if self.allow_all
            || spec.required_cap == CapFlag::None
            || self.granted.contains(&spec.required_cap)
        {
            Ok(spec)
        } else {
            Err(format!(
                "capability denied for `{}`: requires {:?}",
                spec.module_name, spec.required_cap
            ))
        }
    }
}
