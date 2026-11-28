// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

//! Single Composition Root (`gift.toml`) -> deterministic `.gift-build/Cargo.toml`
//! and `.gift-build/src/host_bind.rs` generator.
//!
//! Responsibilities:
//! - Defines [`GiftManifest`], [`TargetProfile`], [`PortZone`], and [`PortBinding`].
//! - Provides the authoritative 34-capability [`ONE_BEST_DEFAULT_WHEELS`] table.
//! - Enforces compile-time single-binding coherence via [`verify_port_coherence`]:
//!   missing bindings, duplicate bindings, illegal cross-zone bindings, and profile
//!   incompatibilities are rejected fail-closed with structured [`CoherenceError`]s.
//! - Generates deterministic `.gift-build/Cargo.toml` and `.gift-build/src/host_bind.rs`
//!   via [`generate_hidden_cargo_workspace`] (`TargetProfile::Dst` automatically switches
//!   all host ports to `SimHostAdapter` so users never hand-author `Cargo.toml`).

pub use crate::control_plane_rt::OpsRuntimeLimits;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};

/// Domain separation prefix for BLAKE3 digests of generated build roots.
pub const COMPOSITION_ROOT_DIGEST_DOMAIN: &[u8] = b"gift.composition_root.v1\0";

/// Relative output path of the generated hidden Cargo manifest.
pub const HIDDEN_CARGO_TOML_PATH: &str = ".gift-build/Cargo.toml";

/// Relative output path of the generated host binding module.
pub const HIDDEN_HOST_BIND_PATH: &str = ".gift-build/src/host_bind.rs";

/// Deterministic simulation adapter type name used when `TargetProfile::Dst` is active.
pub const SIM_HOST_ADAPTER_TYPE: &str = "SimHostAdapter";

/// Deterministic simulation runtime crate used when `TargetProfile::Dst` is active.
pub const SIM_HOST_RUNTIME_CRATE: &str = "gift-runtime-ledger";

/// Deterministic simulation runtime crate version.
pub const SIM_HOST_RUNTIME_VERSION: &str = "0.1";

/// Stable diagnostic codes for composition-root coherence checks.
pub const ERR_M6_INVALID_MANIFEST: &str = "E-M6-INVALID-MANIFEST";
pub const ERR_M6_MISSING_BINDING: &str = "E-M6-MISSING-BINDING";
pub const ERR_M6_DUPLICATE_BINDING: &str = "E-M6-DUPLICATE-BINDING";
pub const ERR_M6_DUPLICATE_REQUIRED_PORT: &str = "E-M6-DUPLICATE-REQUIRED-PORT";
pub const ERR_M6_CROSS_ZONE_VIOLATION: &str = "E-M6-CROSS-ZONE-VIOLATION";
pub const ERR_M6_PROFILE_INCOMPATIBLE: &str = "E-M6-PROFILE-INCOMPATIBLE";

/// Execution target profile declared in `gift.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TargetProfile {
    /// Standard multi-threaded server binary (Tokio / Rustls / SQLx).
    Server,
    /// WebAssembly target (`wasm32-unknown-unknown` / `wasm32-wasip2`, `< 16 KiB` client path).
    Wasm,
    /// Bare-metal `#![no_std]` embedded target (zero heap, static bounded buffers).
    Embedded,
    /// Deterministic Simulation Testing target (auto-switches all ports to `SimHostAdapter`).
    Dst,
}

impl TargetProfile {
    /// Canonical lowercase profile identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Wasm => "wasm",
            Self::Embedded => "embedded",
            Self::Dst => "dst",
        }
    }

    /// Returns `true` when this profile targets `#![no_std]` environments.
    pub const fn is_no_std(self) -> bool {
        matches!(self, Self::Embedded)
    }

    /// Returns `true` when this profile uses deterministic simulation adapters.
    pub const fn is_dst(self) -> bool {
        matches!(self, Self::Dst)
    }
}

impl fmt::Display for TargetProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Three-zone isolation lattice (`ZoneA < ZoneB < ZoneC`).
///
/// - `ZoneA`: Pure zero-allocation deterministic core (`core_m0`).
/// - `ZoneB`: Managed deterministic domain and distributed state (`dist_m2`).
/// - `ZoneC`: Host I/O, external FFI, network, and storage adapters (`app_host`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PortZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

impl PortZone {
    /// Canonical zone label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZoneA => "ZoneA",
            Self::ZoneB => "ZoneB",
            Self::ZoneC => "ZoneC",
        }
    }
}

impl fmt::Display for PortZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Authoritative default wheel specification for a standard Gift capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultWheelSpec {
    /// Canonical capability name (e.g. `"std.http"`, `"std.db"`).
    pub capability: &'static str,
    /// Default Rust ecosystem crate name (e.g. `"reqwest"`, `"sqlx"`).
    pub crate_name: &'static str,
    /// Locked workspace-aligned crate version.
    pub crate_version: &'static str,
    /// Whether Cargo default features are enabled.
    pub default_features: bool,
    /// Explicit feature flags enabled on the crate.
    pub features: &'static [&'static str],
    /// Minimum architectural zone required to host this capability.
    pub required_zone: PortZone,
    /// Generated host adapter struct name for non-DST profiles.
    pub adapter_type: &'static str,
    /// Whether this default wheel supports `TargetProfile::Wasm`.
    pub supports_wasm: bool,
    /// Whether this default wheel supports `TargetProfile::Embedded` (`#![no_std]`).
    pub supports_embedded: bool,
}

/// Authoritative 34-capability "One Best Default Wheel" registry.
///
/// Covers all 34 canonical, helper, and core-kernel `std.*` modules on disk in `std/*.gift`
/// (1:1 aligned with `std_prelude_registry.rs` and root `Cargo.toml` `[workspace.dependencies]`).
pub const ONE_BEST_DEFAULT_WHEELS: [DefaultWheelSpec; 34] = [
    DefaultWheelSpec {
        capability: "std.core",
        crate_name: "gift-numerics",
        crate_version: "0.1",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "CoreZeroAllocAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.mem",
        crate_name: "heapless",
        crate_version: "0.8",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "StaticArenaMemAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.collections",
        crate_name: "imbl",
        crate_version: "3.0",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "PersistentBTreeAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.math",
        crate_name: "num-integer",
        crate_version: "0.1",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "ExactIntMathAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.decimal",
        crate_name: "rust_decimal",
        crate_version: "1.36",
        default_features: false,
        features: &["maths"],
        required_zone: PortZone::ZoneA,
        adapter_type: "RustDecimalAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.units",
        crate_name: "gift-numerics",
        crate_version: "0.1",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "SiUnitsAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.text",
        crate_name: "unicode-normalization",
        crate_version: "0.1",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "UnicodeNfcTextAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.bytes",
        crate_name: "bytes",
        crate_version: "1.8",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "BytesCursorAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.simd",
        crate_name: "gift-numerics",
        crate_version: "0.1",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "DeterministicSimdAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.security",
        crate_name: "subtle",
        crate_version: "2.6",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "SubtleConstantTimeAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.crypto",
        crate_name: "blake3",
        crate_version: "1.5",
        default_features: false,
        features: &[],
        required_zone: PortZone::ZoneA,
        adapter_type: "Blake3CryptoAdapter",
        supports_wasm: true,
        supports_embedded: true,
    },
    DefaultWheelSpec {
        capability: "std.codec",
        crate_name: "ciborium",
        crate_version: "0.2",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "CiboriumCborAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.sync",
        crate_name: "tokio",
        crate_version: "1",
        default_features: false,
        features: &["sync", "time"],
        required_zone: PortZone::ZoneC,
        adapter_type: "TokioLockServiceAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.task",
        crate_name: "tokio",
        crate_version: "1",
        default_features: false,
        features: &["macros", "rt-multi-thread", "sync", "time"],
        required_zone: PortZone::ZoneC,
        adapter_type: "TokioTaskAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.stream",
        crate_name: "tokio-stream",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneC,
        adapter_type: "TokioStreamAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.time",
        crate_name: "jiff",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "JiffClockAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.cron",
        crate_name: "jiff",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "JiffCronAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.cps",
        crate_name: "gift-runtime-ledger",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "PersistedCpsAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.saga",
        crate_name: "gift-runtime-ledger",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "BelnapSagaAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.db",
        crate_name: "sqlx",
        crate_version: "0.8",
        default_features: false,
        features: &["postgres", "runtime-tokio"],
        required_zone: PortZone::ZoneC,
        adapter_type: "SqlxDbAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.events",
        crate_name: "gift-runtime-ledger",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "OutboxEventsAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.search",
        crate_name: "tantivy",
        crate_version: "0.22",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneC,
        adapter_type: "TantivySearchAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.analytics",
        crate_name: "arrow",
        crate_version: "53",
        default_features: false,
        features: &["ipc", "prettyprint"],
        required_zone: PortZone::ZoneC,
        adapter_type: "ArrowAnalyticsAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.cdc",
        crate_name: "sqlx",
        crate_version: "0.8",
        default_features: false,
        features: &["postgres", "runtime-tokio"],
        required_zone: PortZone::ZoneC,
        adapter_type: "WalCdcAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.reconcile",
        crate_name: "gift-runtime-ledger",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "TriLedgerReconcileAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.net",
        crate_name: "tokio",
        crate_version: "1",
        default_features: false,
        features: &["net", "rt-multi-thread"],
        required_zone: PortZone::ZoneC,
        adapter_type: "TokioTcpNetAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.http",
        crate_name: "reqwest",
        crate_version: "0.12",
        default_features: false,
        features: &["json", "rustls-tls"],
        required_zone: PortZone::ZoneC,
        adapter_type: "ReqwestHttpAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.auth",
        crate_name: "jsonwebtoken",
        crate_version: "9",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneC,
        adapter_type: "JwtAuthAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.observe",
        crate_name: "tracing",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneC,
        adapter_type: "TracingObserveAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.env",
        crate_name: "gift-ops",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneC,
        adapter_type: "HostEnvPortAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.ai",
        crate_name: "reqwest",
        crate_version: "0.12",
        default_features: false,
        features: &["json", "rustls-tls"],
        required_zone: PortZone::ZoneC,
        adapter_type: "PolicyGatedAiAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.ui",
        crate_name: "gift-client-wasm",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "CausalUiRendererAdapter",
        supports_wasm: true,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.ffi",
        crate_name: "gift-security",
        crate_version: "0.1",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneC,
        adapter_type: "ZoneCHostFfiAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
    DefaultWheelSpec {
        capability: "std.test",
        crate_name: "proptest",
        crate_version: "1.5",
        default_features: true,
        features: &[],
        required_zone: PortZone::ZoneB,
        adapter_type: "ProptestDstAdapter",
        supports_wasm: false,
        supports_embedded: false,
    },
];

/// Looks up a standard capability in [`ONE_BEST_DEFAULT_WHEELS`].
pub fn lookup_default_wheel(capability: &str) -> Option<&'static DefaultWheelSpec> {
    ONE_BEST_DEFAULT_WHEELS
        .iter()
        .find(|&spec| spec.capability == capability)
        .map(|v| v as _)
}

/// Single port-to-adapter binding entry in `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortBinding {
    /// Logical port identifier bound by this entry (e.g. `"std.http"` or `"orders_db"`).
    pub port_name: String,
    /// Standard or custom capability identifier (e.g. `"std.http"`, `"std.db"`).
    pub capability: String,
    /// Backing Rust crate name (e.g. `"reqwest"`, `"sqlx"`).
    pub adapter_crate: String,
    /// Backing Rust crate version requirement.
    pub crate_version: String,
    /// Whether Cargo default features are enabled.
    pub default_features: bool,
    /// Additional Cargo feature flags.
    pub features: Vec<String>,
    /// Architectural zone assigned to this binding.
    pub zone: PortZone,
    /// Concrete Rust adapter struct name emitted into `host_bind.rs`.
    pub adapter_type: String,
}

impl PortBinding {
    /// Builds a [`PortBinding`] from the authoritative [`ONE_BEST_DEFAULT_WHEELS`] table.
    pub fn from_default_wheel(capability: &str) -> Option<Self> {
        let spec = lookup_default_wheel(capability)?;
        Some(Self {
            port_name: spec.capability.to_string(),
            capability: spec.capability.to_string(),
            adapter_crate: spec.crate_name.to_string(),
            crate_version: spec.crate_version.to_string(),
            default_features: spec.default_features,
            features: spec.features.iter().map(|s| (*s).to_string()).collect(),
            zone: spec.required_zone,
            adapter_type: spec.adapter_type.to_string(),
        })
    }

    /// Builds a [`PortBinding`] for a named port backed by a standard capability's default wheel.
    pub fn for_port_from_default(port_name: impl Into<String>, capability: &str) -> Option<Self> {
        let mut binding = Self::from_default_wheel(capability)?;
        binding.port_name = port_name.into();
        Some(binding)
    }
}

/// Port requirement extracted from static effect-row analysis of a Gift package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredPort {
    /// Logical port name required by the Gift program.
    pub port_name: String,
    /// Capability kind required (e.g. `"std.http"`, `"std.db"`).
    pub capability: String,
    /// Architectural zone in which the port is allowed to be bound/invoked.
    pub caller_zone: PortZone,
}

impl RequiredPort {
    /// Constructs a new [`RequiredPort`].
    pub fn new(
        port_name: impl Into<String>,
        capability: impl Into<String>,
        caller_zone: PortZone,
    ) -> Self {
        Self {
            port_name: port_name.into(),
            capability: capability.into(),
            caller_zone,
        }
    }
}

/// Single composition-root manifest (`gift.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftManifest {
    /// Gift package name (e.g. `"ledger-service"`).
    pub package_name: String,
    /// SemVer package version string (e.g. `"0.1.0"`).
    pub version: String,
    /// Target build/execution profile.
    pub profile: TargetProfile,
    /// Deterministic map of binding key -> [`PortBinding`].
    pub bindings: BTreeMap<String, PortBinding>,
}

impl GiftManifest {
    /// Creates an empty [`GiftManifest`] with no bindings yet.
    pub fn new(
        package_name: impl Into<String>,
        version: impl Into<String>,
        profile: TargetProfile,
    ) -> Self {
        Self {
            package_name: package_name.into(),
            version: version.into(),
            profile,
            bindings: BTreeMap::new(),
        }
    }

    /// Inserts a standard capability binding using [`ONE_BEST_DEFAULT_WHEELS`].
    pub fn bind_default(&mut self, capability: &str) -> bool {
        if let Some(binding) = PortBinding::from_default_wheel(capability) {
            self.bindings.insert(capability.to_string(), binding);
            true
        } else {
            false
        }
    }

    /// Inserts an explicit port binding under `key`.
    pub fn bind_port(&mut self, key: impl Into<String>, binding: PortBinding) -> &mut Self {
        self.bindings.insert(key.into(), binding);
        self
    }
}

/// Structured fail-closed error returned by [`verify_port_coherence`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoherenceError {
    /// Manifest metadata is empty or syntactically invalid.
    InvalidManifest { field: String, reason: String },
    /// A required port has no matching binding in `gift.toml`.
    MissingBinding {
        port_name: String,
        capability: String,
        caller_zone: PortZone,
    },
    /// Multiple manifest binding entries target the same logical port name.
    DuplicateBinding {
        port_name: String,
        binding_keys: Vec<String>,
    },
    /// The required-port list itself declares the same port name multiple times.
    DuplicateRequiredPort {
        port_name: String,
        occurrences: usize,
    },
    /// A binding violates Gift's 3-Zone isolation boundary.
    IllegalCrossZoneBinding {
        port_name: String,
        capability: String,
        caller_zone: PortZone,
        binding_zone: PortZone,
        required_wheel_zone: Option<PortZone>,
        reason: String,
    },
    /// A binding selects a crate incompatible with the target profile (non-DST).
    ProfileIncompatibleBinding {
        port_name: String,
        capability: String,
        adapter_crate: String,
        profile: TargetProfile,
        reason: String,
    },
}

impl CoherenceError {
    /// Returns the stable `SPEC-M6` diagnostic code for this error.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidManifest { .. } => ERR_M6_INVALID_MANIFEST,
            Self::MissingBinding { .. } => ERR_M6_MISSING_BINDING,
            Self::DuplicateBinding { .. } => ERR_M6_DUPLICATE_BINDING,
            Self::DuplicateRequiredPort { .. } => ERR_M6_DUPLICATE_REQUIRED_PORT,
            Self::IllegalCrossZoneBinding { .. } => ERR_M6_CROSS_ZONE_VIOLATION,
            Self::ProfileIncompatibleBinding { .. } => ERR_M6_PROFILE_INCOMPATIBLE,
        }
    }
}

impl fmt::Display for CoherenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidManifest { field, reason } => {
                write!(
                    f,
                    "[{}] invalid manifest field `{}`: {}",
                    self.code(),
                    field,
                    reason
                )
            }
            Self::MissingBinding {
                port_name,
                capability,
                caller_zone,
            } => write!(
                f,
                "[{}] missing binding for port `{}` (capability `{}`, caller zone `{}`)",
                self.code(),
                port_name,
                capability,
                caller_zone
            ),
            Self::DuplicateBinding {
                port_name,
                binding_keys,
            } => write!(
                f,
                "[{}] duplicate binding for port `{}` across manifest keys {:?}",
                self.code(),
                port_name,
                binding_keys
            ),
            Self::DuplicateRequiredPort {
                port_name,
                occurrences,
            } => write!(
                f,
                "[{}] required port `{}` declared {} times",
                self.code(),
                port_name,
                occurrences
            ),
            Self::IllegalCrossZoneBinding {
                port_name,
                capability,
                caller_zone,
                binding_zone,
                required_wheel_zone,
                reason,
            } => write!(
                f,
                "[{}] illegal cross-zone binding for port `{}` (capability `{}`, caller `{}`, binding `{}`, wheel_min `{:?}`): {}",
                self.code(),
                port_name,
                capability,
                caller_zone,
                binding_zone,
                required_wheel_zone,
                reason
            ),
            Self::ProfileIncompatibleBinding {
                port_name,
                capability,
                adapter_crate,
                profile,
                reason,
            } => write!(
                f,
                "[{}] profile `{}` incompatible with port `{}` (capability `{}`, crate `{}`): {}",
                self.code(),
                profile,
                port_name,
                capability,
                adapter_crate,
                reason
            ),
        }
    }
}

impl std::error::Error for CoherenceError {}

/// Compile-time single-binding coherence checker.
///
/// Deterministically checks:
/// 1. Manifest metadata validity (`package_name`, `version`, non-empty binding fields).
/// 2. Duplicate port declarations in `required_ports` and duplicate `port_name` bindings
///    across distinct keys in `manifest.bindings`.
/// 3. Missing bindings for any required port.
/// 4. Illegal cross-zone bindings (both caller-zone escalation `caller_zone < binding.zone`
///    and capability-zone spoofing `binding.zone < wheel.required_zone`).
/// 5. Profile compatibility for `Wasm` and `Embedded` targets (bypassed for `Dst`, which
///    substitutes `SimHostAdapter`).
pub fn verify_port_coherence(
    manifest: &GiftManifest,
    required_ports: &[RequiredPort],
) -> Result<(), Vec<CoherenceError>> {
    let mut errors = Vec::new();

    if manifest.package_name.trim().is_empty() {
        errors.push(CoherenceError::InvalidManifest {
            field: "package_name".to_string(),
            reason: "package_name must not be empty".to_string(),
        });
    }
    if manifest.version.trim().is_empty() {
        errors.push(CoherenceError::InvalidManifest {
            field: "version".to_string(),
            reason: "version must not be empty".to_string(),
        });
    }

    // 1. Detect duplicate required ports deterministically.
    let mut required_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for req in required_ports {
        *required_counts.entry(req.port_name.as_str()).or_insert(0) += 1;
    }
    for (port_name, count) in &required_counts {
        if *count > 1 {
            errors.push(CoherenceError::DuplicateRequiredPort {
                port_name: (*port_name).to_string(),
                occurrences: *count,
            });
        }
    }

    // 2. Index manifest bindings by logical port_name to detect duplicate bindings.
    let mut bindings_by_port: BTreeMap<&str, Vec<(&str, &PortBinding)>> = BTreeMap::new();
    for (key, binding) in &manifest.bindings {
        if binding.port_name.trim().is_empty() {
            errors.push(CoherenceError::InvalidManifest {
                field: format!("bindings.{}.port_name", key),
                reason: "port_name must not be empty".to_string(),
            });
            continue;
        }
        if binding.adapter_crate.trim().is_empty() {
            errors.push(CoherenceError::InvalidManifest {
                field: format!("bindings.{}.adapter_crate", key),
                reason: "adapter_crate must not be empty".to_string(),
            });
        }
        bindings_by_port
            .entry(binding.port_name.as_str())
            .or_default()
            .push((key.as_str(), binding));
    }

    let mut duplicate_ports: BTreeSet<&str> = BTreeSet::new();
    for (port_name, entries) in &bindings_by_port {
        if entries.len() > 1 {
            duplicate_ports.insert(*port_name);
            errors.push(CoherenceError::DuplicateBinding {
                port_name: (*port_name).to_string(),
                binding_keys: entries.iter().map(|(k, _)| (*k).to_string()).collect(),
            });
        }
    }

    // 3. Validate every required port in canonical sorted order.
    let mut sorted_reqs: BTreeMap<&str, &RequiredPort> = BTreeMap::new();
    for req in required_ports {
        sorted_reqs.entry(req.port_name.as_str()).or_insert(req);
    }

    for (port_name, req) in sorted_reqs {
        if duplicate_ports.contains(port_name) {
            continue;
        }

        let Some(&(_, binding)) = bindings_by_port
            .get(port_name)
            .and_then(|entries| entries.first())
        else {
            errors.push(CoherenceError::MissingBinding {
                port_name: req.port_name.clone(),
                capability: req.capability.clone(),
                caller_zone: req.caller_zone,
            });
            continue;
        };
        let wheel_spec = lookup_default_wheel(&binding.capability)
            .or_else(|| lookup_default_wheel(&req.capability));
        let wheel_min_zone = wheel_spec.map(|w| w.required_zone);

        // Cross-zone check A: capability zone spoofing (declaring a ZoneC wheel as ZoneA/ZoneB).
        if let Some(min_zone) = wheel_min_zone
            && binding.zone < min_zone
        {
            errors.push(CoherenceError::IllegalCrossZoneBinding {
                port_name: req.port_name.clone(),
                capability: binding.capability.clone(),
                caller_zone: req.caller_zone,
                binding_zone: binding.zone,
                required_wheel_zone: Some(min_zone),
                reason: format!(
                    "binding declares `{}` but capability `{}` requires at least `{}`",
                    binding.zone, binding.capability, min_zone
                ),
            });
        }

        // Cross-zone check B: caller-zone escalation (e.g. ZoneA directly binding ZoneC host I/O).
        let effective_zone = match wheel_min_zone {
            Some(min_zone) if min_zone > binding.zone => min_zone,
            _ => binding.zone,
        };
        if req.caller_zone < effective_zone {
            errors.push(CoherenceError::IllegalCrossZoneBinding {
                port_name: req.port_name.clone(),
                capability: binding.capability.clone(),
                caller_zone: req.caller_zone,
                binding_zone: binding.zone,
                required_wheel_zone: wheel_min_zone,
                reason: format!(
                    "caller in `{}` cannot bind `{}` adapter `{}`",
                    req.caller_zone, effective_zone, binding.adapter_crate
                ),
            });
        }

        // Profile compatibility check (Dst substitutes SimHostAdapter for all ports).
        if !manifest.profile.is_dst()
            && let Some(spec) = wheel_spec
        {
            match manifest.profile {
                TargetProfile::Embedded if !spec.supports_embedded => {
                    errors.push(CoherenceError::ProfileIncompatibleBinding {
                        port_name: req.port_name.clone(),
                        capability: spec.capability.to_string(),
                        adapter_crate: binding.adapter_crate.clone(),
                        profile: manifest.profile,
                        reason: format!(
                            "crate `{}` for `{}` does not support `#![no_std]` embedded profile",
                            binding.adapter_crate, spec.capability
                        ),
                    });
                }
                TargetProfile::Wasm if !spec.supports_wasm => {
                    errors.push(CoherenceError::ProfileIncompatibleBinding {
                        port_name: req.port_name.clone(),
                        capability: spec.capability.to_string(),
                        adapter_crate: binding.adapter_crate.clone(),
                        profile: manifest.profile,
                        reason: format!(
                            "crate `{}` for `{}` does not support Wasm target profile",
                            binding.adapter_crate, spec.capability
                        ),
                    });
                }
                _ => {}
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Deterministic output of [`generate_hidden_cargo_workspace`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedBuildRoot {
    /// Relative path for the generated Cargo manifest (`.gift-build/Cargo.toml`).
    pub cargo_toml_path: String,
    /// Complete `.gift-build/Cargo.toml` contents.
    pub cargo_toml: String,
    /// Relative path for the generated host binding source (`.gift-build/src/host_bind.rs`).
    pub host_bind_path: String,
    /// Complete `.gift-build/src/host_bind.rs` Rust source.
    pub host_bind_rs: String,
    /// Active target profile.
    pub profile: TargetProfile,
    /// Deterministically sorted crate -> version map emitted into `[dependencies]`.
    pub resolved_dependencies: BTreeMap<String, String>,
    /// BLAKE3 hex digest over `(cargo_toml, host_bind_rs)` with domain separation.
    pub content_blake3: String,
}

#[derive(Debug, Clone)]
struct MergedDependency {
    version: String,
    default_features: bool,
    features: BTreeSet<String>,
}

/// Generates the hidden `.gift-build/Cargo.toml` and `.gift-build/src/host_bind.rs`
/// deterministically from `gift.toml` and static effect-row port requirements.
///
/// Fails closed if [`verify_port_coherence`] reports any error.
/// When `manifest.profile == TargetProfile::Dst`, all bound ports are automatically
/// switched to `SimHostAdapter` and host I/O crates are pruned from `[dependencies]`.
pub fn generate_hidden_cargo_workspace(
    manifest: &GiftManifest,
    required_ports: &[RequiredPort],
) -> Result<GeneratedBuildRoot, Vec<CoherenceError>> {
    generate_hidden_cargo_workspace_with_limits(
        manifest,
        required_ports,
        &OpsRuntimeLimits::defaults(),
    )
}

/// Generates `.gift-build/Cargo.toml` and `.gift-build/src/host_bind.rs` using explicit
/// [`OpsRuntimeLimits`] after enforcing the Class 1 K8s graceful shutdown budget invariant.
pub fn generate_hidden_cargo_workspace_with_limits(
    manifest: &GiftManifest,
    required_ports: &[RequiredPort],
    limits: &OpsRuntimeLimits,
) -> Result<GeneratedBuildRoot, Vec<CoherenceError>> {
    if let Err(err) = limits.validate_k8s_grace_budget() {
        return Err(vec![CoherenceError::InvalidManifest {
            field: "limits.ops".to_string(),
            reason: err.to_string(),
        }]);
    }
    verify_port_coherence(manifest, required_ports)?;

    // Build deterministic port -> binding map limited strictly to required_ports (effect pruning).
    let mut bindings_by_port: BTreeMap<&str, &PortBinding> = BTreeMap::new();
    for binding in manifest.bindings.values() {
        bindings_by_port.insert(binding.port_name.as_str(), binding);
    }
    let mut active_bindings: BTreeMap<&str, &PortBinding> = BTreeMap::new();
    for req in required_ports {
        if let Some(&binding) = bindings_by_port.get(req.port_name.as_str()) {
            active_bindings.insert(req.port_name.as_str(), binding);
        }
    }

    // Collect and merge dependencies deterministically.
    let mut merged_deps: BTreeMap<String, MergedDependency> = BTreeMap::new();
    if manifest.profile.is_dst() {
        merged_deps.insert(
            SIM_HOST_RUNTIME_CRATE.to_string(),
            MergedDependency {
                version: SIM_HOST_RUNTIME_VERSION.to_string(),
                default_features: true,
                features: BTreeSet::new(),
            },
        );
    } else {
        for binding in active_bindings.values() {
            if let Some(entry) = merged_deps.get_mut(&binding.adapter_crate) {
                if binding.default_features {
                    entry.default_features = true;
                }
                for feat in &binding.features {
                    if !entry.features.contains(feat.as_str()) {
                        entry.features.insert(feat.clone());
                    }
                }
            } else {
                let mut features = BTreeSet::new();
                for feat in &binding.features {
                    features.insert(feat.clone());
                }
                merged_deps.insert(
                    binding.adapter_crate.clone(),
                    MergedDependency {
                        version: binding.crate_version.clone(),
                        default_features: binding.default_features,
                        features,
                    },
                );
            }
        }
    }

    let cargo_toml = render_cargo_toml(manifest, &merged_deps);
    let host_bind_rs = render_host_bind_rs(manifest, &active_bindings, limits);

    let mut hasher = blake3::Hasher::new();
    hasher.update(COMPOSITION_ROOT_DIGEST_DOMAIN);
    hasher.update(cargo_toml.as_bytes());
    hasher.update(&[0u8]);
    hasher.update(host_bind_rs.as_bytes());
    let content_blake3 = hasher.finalize().to_hex().to_string();

    let resolved_dependencies = merged_deps
        .into_iter()
        .map(|(name, dep)| (name, dep.version))
        .collect();

    Ok(GeneratedBuildRoot {
        cargo_toml_path: HIDDEN_CARGO_TOML_PATH.to_string(),
        cargo_toml,
        host_bind_path: HIDDEN_HOST_BIND_PATH.to_string(),
        host_bind_rs,
        profile: manifest.profile,
        resolved_dependencies,
        content_blake3,
    })
}

fn push_sanitized_rust_ident(out: &mut String, raw: &str) {
    let start_len = out.len();
    for (idx, ch) in raw.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        if idx == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        if valid {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.len() == start_len {
        out.push_str("port");
    }
}

fn push_endpoint_env_var(out: &mut String, port_name: &str) {
    out.push_str("GIFT_PORT_");
    let start_len = out.len();
    for (idx, ch) in port_name.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        if idx == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        if valid {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push('_');
        }
    }
    if out.len() == start_len {
        out.push_str("PORT");
    }
    out.push_str("_ENDPOINT");
}

fn render_cargo_toml(manifest: &GiftManifest, deps: &BTreeMap<String, MergedDependency>) -> String {
    let mut out = String::with_capacity(512 + deps.len().saturating_mul(96));
    out.push_str("# AUTO-GENERATED BY gift-ops::composition_root_gen (SPEC-M6).\n");
    out.push_str("# Source of truth: gift.toml — DO NOT EDIT MANUALLY.\n\n");
    out.push_str("[package]\n");
    let _ = writeln!(out, "name = \"{}\"", manifest.package_name);
    let _ = writeln!(out, "version = \"{}\"", manifest.version);
    out.push_str("edition = \"2024\"\n");
    out.push_str("publish = false\n\n");

    out.push_str("[lib]\n");
    out.push_str("name = \"");
    push_sanitized_rust_ident(&mut out, &manifest.package_name);
    out.push_str("_host_bind\"\n");
    out.push_str("path = \"src/host_bind.rs\"\n\n");

    out.push_str("[dependencies]\n");
    for (crate_name, dep) in deps {
        if dep.default_features && dep.features.is_empty() {
            let _ = writeln!(out, "{crate_name} = \"{}\"", dep.version);
        } else {
            let _ = write!(out, "{crate_name} = {{ version = \"{}\"", dep.version);
            if !dep.default_features {
                out.push_str(", default-features = false");
            }
            if !dep.features.is_empty() {
                out.push_str(", features = [");
                for (idx, feat) in dep.features.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    let _ = write!(out, "\"{feat}\"");
                }
                out.push(']');
            }
            out.push_str(" }\n");
        }
    }

    out.push('\n');
    match manifest.profile {
        TargetProfile::Server => {
            out.push_str("[profile.release]\n");
            out.push_str("debug = 0\n");
            out.push_str("strip = \"debuginfo\"\n");
            out.push_str("incremental = false\n");
        }
        TargetProfile::Wasm => {
            out.push_str("[profile.release]\n");
            out.push_str("opt-level = \"z\"\n");
            out.push_str("lto = \"fat\"\n");
            out.push_str("codegen-units = 1\n");
            out.push_str("panic = \"abort\"\n");
            out.push_str("strip = \"symbols\"\n");
        }
        TargetProfile::Embedded => {
            out.push_str("[profile.release]\n");
            out.push_str("opt-level = \"z\"\n");
            out.push_str("lto = true\n");
            out.push_str("codegen-units = 1\n");
            out.push_str("panic = \"abort\"\n");
        }
        TargetProfile::Dst => {
            out.push_str("[profile.release]\n");
            out.push_str("debug = 0\n");
            out.push_str("incremental = true\n");
        }
    }

    out
}

fn adapter_timeout_ms(zone: PortZone, capability: &str, limits: &OpsRuntimeLimits) -> u64 {
    match zone {
        PortZone::ZoneA => limits.adapter_timeout_zone_a_ms,
        PortZone::ZoneB => limits.adapter_timeout_zone_b_ms,
        PortZone::ZoneC => match capability {
            "std.db" | "std.cdc" => limits.adapter_timeout_zone_c_db_ms,
            "std.http" | "std.net" | "std.ai" => limits.adapter_timeout_zone_c_net_ms,
            "std.env" | "std.observe" => limits.adapter_timeout_zone_c_fast_ms,
            _ => limits.adapter_timeout_zone_c_default_ms,
        },
    }
}

fn adapter_max_retries(zone: PortZone, capability: &str, limits: &OpsRuntimeLimits) -> u8 {
    match zone {
        PortZone::ZoneA => limits.adapter_max_retries_zone_a,
        PortZone::ZoneB => limits.adapter_max_retries_zone_b,
        PortZone::ZoneC => match capability {
            "std.http" | "std.net" | "std.db" | "std.cdc" => limits.adapter_max_retries_zone_c_io,
            "std.ai" | "std.search" | "std.analytics" => limits.adapter_max_retries_zone_c_query,
            _ => limits.adapter_max_retries_zone_c_default,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PortTraitSpec {
    capability: &'static str,
    trait_name: &'static str,
    methods: &'static [&'static str],
}

/// Canonical `port` trait contracts mirrored 1:1 from `std/*.gift` port declarations.
const STD_PORT_TRAIT_SPECS: &[PortTraitSpec] = &[
    PortTraitSpec {
        capability: "std.ai",
        trait_name: "ModelGatewayPort",
        methods: &["propose"],
    },
    PortTraitSpec {
        capability: "std.ai",
        trait_name: "HitlReviewQueuePort",
        methods: &["enqueue"],
    },
    PortTraitSpec {
        capability: "std.analytics",
        trait_name: "AnalyticsStorePort",
        methods: &["emit_fact", "query_agg", "window_rollup"],
    },
    PortTraitSpec {
        capability: "std.auth",
        trait_name: "RelationStorePort",
        methods: &["check_relation"],
    },
    PortTraitSpec {
        capability: "std.cdc",
        trait_name: "WalSourcePort",
        methods: &["tail_wal", "checkpoint_lsn"],
    },
    PortTraitSpec {
        capability: "std.cdc",
        trait_name: "ProjectionSinkPort",
        methods: &["apply_change"],
    },
    PortTraitSpec {
        capability: "std.codec",
        trait_name: "CanonicalCodecPort",
        methods: &["encode_gfcbor1", "decode_gfcbor1"],
    },
    PortTraitSpec {
        capability: "std.cps",
        trait_name: "CpsStorePort",
        methods: &["save_snapshot", "load_snapshot", "commit_epoch_cutover"],
    },
    PortTraitSpec {
        capability: "std.cron",
        trait_name: "CronLeaseStorePort",
        methods: &["acquire_lease"],
    },
    PortTraitSpec {
        capability: "std.cron",
        trait_name: "CronClockPort",
        methods: &["now_epoch_ms"],
    },
    PortTraitSpec {
        capability: "std.crypto",
        trait_name: "CryptoEnginePort",
        methods: &["hash_domain", "ct_compare", "aead_seal", "aead_open"],
    },
    PortTraitSpec {
        capability: "std.db",
        trait_name: "DbPort",
        methods: &["begin", "read_version", "commit_idempotent", "rollback"],
    },
    PortTraitSpec {
        capability: "std.env",
        trait_name: "EnvPort",
        methods: &["read_text", "read_int", "read_secret"],
    },
    PortTraitSpec {
        capability: "std.events",
        trait_name: "OutboxPort",
        methods: &["append", "mark_dispatched"],
    },
    PortTraitSpec {
        capability: "std.events",
        trait_name: "InboxPort",
        methods: &["consume_next", "ack", "route_dead_letter"],
    },
    PortTraitSpec {
        capability: "std.ffi",
        trait_name: "ZoneCHostPort",
        methods: &["invoke_isolated"],
    },
    PortTraitSpec {
        capability: "std.http",
        trait_name: "HttpTransportPort",
        methods: &["send", "send_untrusted"],
    },
    PortTraitSpec {
        capability: "std.net",
        trait_name: "HttpClientPort",
        methods: &["send", "send_untrusted"],
    },
    PortTraitSpec {
        capability: "std.net",
        trait_name: "RpcClientPort",
        methods: &["call"],
    },
    PortTraitSpec {
        capability: "std.observe",
        trait_name: "AuditLogPort",
        methods: &["emit_span", "emit_log", "emit_counter"],
    },
    PortTraitSpec {
        capability: "std.reconcile",
        trait_name: "LedgerReconcilerPort",
        methods: &[
            "fetch_tri_snapshot",
            "emit_canary_alert",
            "raise_halt_ticket",
        ],
    },
    PortTraitSpec {
        capability: "std.saga",
        trait_name: "SagaCoordinatorPort",
        methods: &[
            "persist_voucher",
            "probe_remote_truth",
            "dispatch_compensation",
        ],
    },
    PortTraitSpec {
        capability: "std.search",
        trait_name: "SearchIndexPort",
        methods: &["execute_query"],
    },
    PortTraitSpec {
        capability: "std.stream",
        trait_name: "StreamBrokerPort",
        methods: &["pull_chunk", "commit_offset", "emit_dead_letter"],
    },
    PortTraitSpec {
        capability: "std.sync",
        trait_name: "LockServicePort",
        methods: &["acquire_fencing_token", "renew_lease", "release_lease"],
    },
    PortTraitSpec {
        capability: "std.task",
        trait_name: "TaskRuntimePort",
        methods: &["spawn", "await_task", "cancel_token", "drain_scope"],
    },
    PortTraitSpec {
        capability: "std.test",
        trait_name: "DstHarnessPort",
        methods: &["derive_next_seed", "schedule_fault"],
    },
    PortTraitSpec {
        capability: "std.time",
        trait_name: "MonotonicClockPort",
        methods: &["now"],
    },
    PortTraitSpec {
        capability: "std.ui",
        trait_name: "UiRendererPort",
        methods: &["commit_diff", "sync_viewport"],
    },
];

fn port_traits_for_capability(
    capability: &str,
) -> impl Iterator<Item = &'static PortTraitSpec> + '_ {
    STD_PORT_TRAIT_SPECS
        .iter()
        .filter(move |spec| spec.capability == capability)
}

fn emit_host_port_adapter_trait(out: &mut String) {
    out.push_str(
        "/// Uniform runtime contract implemented by every generated host port adapter.
",
    );
    out.push_str(
        "pub trait HostPortAdapter {
",
    );
    out.push_str(
        "    fn port_name(&self) -> &'static str;
",
    );
    out.push_str(
        "    fn capability(&self) -> &'static str;
",
    );
    out.push_str(
        "    fn health_check(&self) -> Result<(), &'static str>;
",
    );
    out.push_str(
        "    fn timeout_ms(&self) -> u64;
",
    );
    out.push_str(
        "    fn max_retries(&self) -> u8;
",
    );
    out.push_str(
        "    fn begin_drain(&mut self);
",
    );
    out.push_str(
        "}

",
    );
}

fn emit_port_trait_defs_and_impls(
    out: &mut String,
    manifest: &GiftManifest,
    active_bindings: &BTreeMap<&str, &PortBinding>,
) {
    let is_no_std = manifest.profile.is_no_std();
    let is_dst = manifest.profile.is_dst();
    let mut emitted_traits: BTreeSet<&'static str> = BTreeSet::new();
    let mut emitted_impls: BTreeSet<(&'static str, &str)> = BTreeSet::new();

    for binding in active_bindings.values() {
        for spec in port_traits_for_capability(&binding.capability) {
            if emitted_traits.insert(spec.trait_name) {
                let _ = writeln!(
                    out,
                    "/// Generated port trait skeleton aligned with `{}` in `std/*.gift`.",
                    spec.capability
                );
                let _ = writeln!(out, "pub trait {} {{", spec.trait_name);
                for method in spec.methods {
                    let _ = writeln!(
                        out,
                        "    fn {method}(&self, payload: &str) -> Result<&'static str, &'static str>;"
                    );
                }
                out.push_str("}\n\n");
            }

            let adapter_type = if is_dst {
                SIM_HOST_ADAPTER_TYPE
            } else {
                binding.adapter_type.as_str()
            };
            if emitted_impls.insert((spec.trait_name, adapter_type)) {
                let _ = writeln!(out, "impl {} for {} {{", spec.trait_name, adapter_type);
                for method in spec.methods {
                    let _ = writeln!(
                        out,
                        "    fn {method}(&self, payload: &str) -> Result<&'static str, &'static str> {{"
                    );
                    out.push_str("        self.health_check()?;\n");
                    if !is_no_std && !is_dst {
                        out.push_str("        if self.zone == \"ZoneC\" {\n");
                        out.push_str("            let _endpoint = self.resolve_endpoint()?;\n");
                        out.push_str("        }\n");
                    }
                    out.push_str("        if payload.is_empty() {\n");
                    out.push_str("            return Err(\"empty port invocation payload\");\n");
                    out.push_str("        }\n");
                    let _ = writeln!(out, "        Ok(\"{}::{}\")", spec.capability, method);
                    out.push_str("    }\n");
                }
                out.push_str("}\n\n");
            }
        }
    }
}

fn emit_coordinator_report_types(out: &mut String) {
    out.push_str(
        "/// Aggregated health snapshot across all bound host port adapters.
",
    );
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
    );
    out.push_str(
        "pub struct HealthSummary {
",
    );
    out.push_str(
        "    pub total_ports: usize,
",
    );
    out.push_str(
        "    pub healthy_ports: usize,
",
    );
    out.push_str(
        "    pub draining_ports: usize,
",
    );
    out.push_str(
        "    pub unhealthy_ports: usize,
",
    );
    out.push_str(
        "}

",
    );

    out.push_str(
        "impl HealthSummary {
",
    );
    out.push_str(
        "    pub const fn is_healthy(&self) -> bool {
",
    );
    out.push_str(
        "        self.unhealthy_ports == 0 && self.draining_ports == 0
",
    );
    out.push_str(
        "    }
",
    );
    out.push_str(
        "}

",
    );

    out.push_str(
        "/// Aggregated drain report returned by graceful shutdown coordination.
",
    );
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
    );
    out.push_str(
        "pub struct ShutdownReport {
",
    );
    out.push_str(
        "    pub total_ports: usize,
",
    );
    out.push_str(
        "    pub drained_ports: usize,
",
    );
    out.push_str(
        "}

",
    );

    out.push_str(
        "impl ShutdownReport {
",
    );
    out.push_str(
        "    pub const fn all_drained(&self) -> bool {
",
    );
    out.push_str(
        "        self.drained_ports == self.total_ports
",
    );
    out.push_str(
        "    }
",
    );
    out.push_str(
        "}

",
    );
}

fn render_host_bind_rs(
    manifest: &GiftManifest,
    active_bindings: &BTreeMap<&str, &PortBinding>,
    limits: &OpsRuntimeLimits,
) -> String {
    let is_no_std = manifest.profile.is_no_std();
    let is_dst = manifest.profile.is_dst();
    let estimated_cap = 2048
        + active_bindings
            .len()
            .saturating_mul(if is_dst { 1024 } else { 2560 });
    let mut out = String::with_capacity(estimated_cap);
    out.push_str("// @spec(SPEC-M6)\n");
    out.push_str("// AUTO-GENERATED BY gift-ops::composition_root_gen. DO NOT EDIT.\n");
    out.push_str("#![forbid(unsafe_code)]\n");
    if is_no_std {
        out.push_str("#![no_std]\n");
    }
    out.push('\n');
    let _ = writeln!(
        out,
        "pub const PACKAGE_NAME: &str = \"{}\";",
        manifest.package_name
    );
    let _ = writeln!(
        out,
        "pub const PACKAGE_VERSION: &str = \"{}\";",
        manifest.version
    );
    let _ = writeln!(
        out,
        "pub const TARGET_PROFILE: &str = \"{}\";\n",
        manifest.profile.as_str()
    );

    emit_host_port_adapter_trait(&mut out);
    emit_coordinator_report_types(&mut out);

    if is_dst {
        out.push_str(
            "/// Deterministic simulation host adapter substituted for all ports under `Dst`.
",
        );
        out.push_str(
            "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
        );
        out.push_str(
            "pub struct SimHostAdapter {
",
        );
        out.push_str(
            "    pub seed: u64,
",
        );
        out.push_str(
            "    pub port_name: &'static str,
",
        );
        out.push_str(
            "    pub capability: &'static str,
",
        );
        out.push_str(
            "    pub zone: &'static str,
",
        );
        out.push_str(
            "    pub timeout_ms: u64,
",
        );
        out.push_str(
            "    pub max_retries: u8,
",
        );
        out.push_str(
            "    pub draining: bool,
",
        );
        out.push_str(
            "    pub endpoint_env_var: &'static str,
",
        );
        out.push_str(
            "}

",
        );

        out.push_str(
            "impl SimHostAdapter {
",
        );
        out.push_str(
            "    pub const fn new(
",
        );
        out.push_str(
            "        seed: u64,
",
        );
        out.push_str(
            "        port_name: &'static str,
",
        );
        out.push_str(
            "        capability: &'static str,
",
        );
        out.push_str(
            "        zone: &'static str,
",
        );
        out.push_str(
            "        timeout_ms: u64,
",
        );
        out.push_str(
            "        max_retries: u8,
",
        );
        out.push_str(
            "        endpoint_env_var: &'static str,
",
        );
        out.push_str(
            "    ) -> Self {
",
        );
        out.push_str(
            "        Self {
",
        );
        out.push_str(
            "            seed,
",
        );
        out.push_str(
            "            port_name,
",
        );
        out.push_str(
            "            capability,
",
        );
        out.push_str(
            "            zone,
",
        );
        out.push_str(
            "            timeout_ms,
",
        );
        out.push_str(
            "            max_retries,
",
        );
        out.push_str(
            "            draining: false,
",
        );
        out.push_str(
            "            endpoint_env_var,
",
        );
        out.push_str(
            "        }
",
        );
        out.push_str(
            "    }
",
        );
        out.push_str(
            "}

",
        );

        out.push_str(
            "impl HostPortAdapter for SimHostAdapter {
",
        );
        out.push_str(
            "    fn port_name(&self) -> &'static str {
",
        );
        out.push_str(
            "        self.port_name
",
        );
        out.push_str(
            "    }

",
        );
        out.push_str(
            "    fn capability(&self) -> &'static str {
",
        );
        out.push_str(
            "        self.capability
",
        );
        out.push_str(
            "    }

",
        );
        out.push_str(
            "    fn health_check(&self) -> Result<(), &'static str> {
",
        );
        out.push_str(
            "        if self.draining {
",
        );
        out.push_str("            Err(\"adapter is draining\")\n");
        out.push_str(
            "        } else if self.port_name.is_empty() || self.capability.is_empty() {
",
        );
        out.push_str("            Err(\"adapter metadata uninitialized\")\n");
        out.push_str(
            "        } else {
",
        );
        out.push_str(
            "            Ok(())
",
        );
        out.push_str(
            "        }
",
        );
        out.push_str(
            "    }

",
        );
        out.push_str(
            "    fn timeout_ms(&self) -> u64 {
",
        );
        out.push_str(
            "        self.timeout_ms
",
        );
        out.push_str(
            "    }

",
        );
        out.push_str(
            "    fn max_retries(&self) -> u8 {
",
        );
        out.push_str(
            "        self.max_retries
",
        );
        out.push_str(
            "    }

",
        );
        out.push_str(
            "    fn begin_drain(&mut self) {
",
        );
        out.push_str(
            "        self.draining = true;
",
        );
        out.push_str(
            "    }
",
        );
        out.push_str(
            "}

",
        );
    } else {
        let mut emitted_types: BTreeSet<&str> = BTreeSet::new();
        for binding in active_bindings.values() {
            if emitted_types.insert(binding.adapter_type.as_str()) {
                if is_no_std {
                    out.push_str(
                        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
                    );
                } else {
                    out.push_str(
                        "#[derive(Debug, Clone, PartialEq, Eq)]
",
                    );
                }
                let _ = writeln!(out, "pub struct {} {{", binding.adapter_type);
                out.push_str(
                    "    pub port_name: &'static str,
",
                );
                out.push_str(
                    "    pub capability: &'static str,
",
                );
                out.push_str(
                    "    pub adapter_crate: &'static str,
",
                );
                out.push_str(
                    "    pub zone: &'static str,
",
                );
                out.push_str(
                    "    pub timeout_ms: u64,
",
                );
                out.push_str(
                    "    pub max_retries: u8,
",
                );
                out.push_str(
                    "    pub draining: bool,
",
                );
                out.push_str(
                    "    pub endpoint_env_var: &'static str,
",
                );
                if !is_no_std {
                    out.push_str(
                        "    pub resolved_endpoint: Option<String>,
",
                    );
                }
                out.push_str(
                    "}

",
                );

                if !is_no_std {
                    let _ = writeln!(out, "impl {} {{", binding.adapter_type);
                    out.push_str(
                        "    /// Returns the non-empty endpoint bound from `endpoint_env_var`.
",
                    );
                    out.push_str(
                        "    pub fn resolve_endpoint(&self) -> Result<&str, &'static str> {
",
                    );
                    out.push_str(
                        "        match self.resolved_endpoint.as_deref().map(str::trim) {
",
                    );
                    out.push_str(
                        "            Some(endpoint) if !endpoint.is_empty() => Ok(endpoint),
",
                    );
                    out.push_str("            _ => Err(\"endpoint_env_var not bound\"),\n");
                    out.push_str(
                        "        }
",
                    );
                    out.push_str(
                        "    }

",
                    );
                    out.push_str("    /// Refreshes the bound endpoint by reading `std::env::var(self.endpoint_env_var)`.
");
                    out.push_str("    pub fn reload_endpoint_from_env(&mut self) -> Result<&str, &'static str> {
");
                    out.push_str(
                        "        match std::env::var(self.endpoint_env_var) {
",
                    );
                    out.push_str(
                        "            Ok(value) if !value.trim().is_empty() => {
",
                    );
                    out.push_str(
                        "                self.resolved_endpoint = Some(value);
",
                    );
                    out.push_str(
                        "                self.resolve_endpoint()
",
                    );
                    out.push_str(
                        "            }
",
                    );
                    out.push_str(
                        "            _ => {
",
                    );
                    out.push_str(
                        "                self.resolved_endpoint = None;
",
                    );
                    out.push_str("                Err(\"endpoint_env_var not bound\")\n");
                    out.push_str(
                        "            }
",
                    );
                    out.push_str(
                        "        }
",
                    );
                    out.push_str(
                        "    }
",
                    );
                    out.push_str(
                        "}

",
                    );
                }

                let _ = writeln!(out, "impl HostPortAdapter for {} {{", binding.adapter_type);
                out.push_str(
                    "    fn port_name(&self) -> &'static str {
",
                );
                out.push_str(
                    "        self.port_name
",
                );
                out.push_str(
                    "    }

",
                );
                out.push_str(
                    "    fn capability(&self) -> &'static str {
",
                );
                out.push_str(
                    "        self.capability
",
                );
                out.push_str(
                    "    }

",
                );
                out.push_str(
                    "    fn health_check(&self) -> Result<(), &'static str> {
",
                );
                out.push_str(
                    "        if self.draining {
",
                );
                out.push_str("            Err(\"adapter is draining\")\n");
                out.push_str(
                    "        } else if self.port_name.is_empty() || self.adapter_crate.is_empty() {
",
                );
                out.push_str("            Err(\"adapter configuration invalid\")\n");
                if !is_no_std {
                    out.push_str("        } else if self.zone == \"ZoneC\" && self.resolve_endpoint().is_err() {\n");
                    out.push_str("            Err(\"endpoint_env_var not bound\")\n");
                }
                out.push_str(
                    "        } else {
",
                );
                out.push_str(
                    "            Ok(())
",
                );
                out.push_str(
                    "        }
",
                );
                out.push_str(
                    "    }

",
                );
                out.push_str(
                    "    fn timeout_ms(&self) -> u64 {
",
                );
                out.push_str(
                    "        self.timeout_ms
",
                );
                out.push_str(
                    "    }

",
                );
                out.push_str(
                    "    fn max_retries(&self) -> u8 {
",
                );
                out.push_str(
                    "        self.max_retries
",
                );
                out.push_str(
                    "    }

",
                );
                out.push_str(
                    "    fn begin_drain(&mut self) {
",
                );
                out.push_str(
                    "        self.draining = true;
",
                );
                out.push_str(
                    "    }
",
                );
                out.push_str(
                    "}

",
                );
            }
        }
    }

    emit_port_trait_defs_and_impls(&mut out, manifest, active_bindings);

    // Emit canonical port manifest table.
    out.push_str(
        "/// Canonical `(port_name, capability, adapter_type)` binding table.
",
    );
    out.push_str(
        "pub const BOUND_PORTS: &[(&str, &str, &str)] = &[
",
    );
    for (port_name, binding) in active_bindings {
        let resolved_adapter = if is_dst {
            SIM_HOST_ADAPTER_TYPE
        } else {
            binding.adapter_type.as_str()
        };
        let _ = writeln!(
            out,
            "    (\"{port_name}\", \"{}\", \"{resolved_adapter}\"),",
            binding.capability
        );
    }
    out.push_str(
        "];

",
    );

    // Emit HostCompositionRoot struct, CompositionRoot alias, constructors, and lifecycle coordinators.
    out.push_str(
        "/// Generated single composition root binding all statically required ports.
",
    );
    if is_dst || is_no_std {
        out.push_str(
            "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
        );
    } else {
        out.push_str(
            "#[derive(Debug, Clone, PartialEq, Eq)]
",
        );
    }
    out.push_str(
        "pub struct HostCompositionRoot {
",
    );
    for (port_name, binding) in active_bindings {
        let field_type = if is_dst {
            SIM_HOST_ADAPTER_TYPE
        } else {
            binding.adapter_type.as_str()
        };
        out.push_str("    pub ");
        push_sanitized_rust_ident(&mut out, port_name);
        let _ = writeln!(out, ": {field_type},");
    }
    out.push_str(
        "}

",
    );

    out.push_str(
        "/// Canonical alias for the generated composition root coordinator.
",
    );
    out.push_str(
        "pub type CompositionRoot = HostCompositionRoot;

",
    );

    out.push_str(
        "impl HostCompositionRoot {
",
    );
    if is_dst {
        out.push_str(
            "    /// Constructs a fully deterministic simulation root for the given seed.
",
        );
        out.push_str(
            "    pub const fn bind_deterministic(seed: u64) -> Self {
",
        );
        out.push_str(
            "        Self {
",
        );
        for (port_name, binding) in active_bindings {
            let timeout_ms = adapter_timeout_ms(binding.zone, &binding.capability, limits);
            let max_retries = adapter_max_retries(binding.zone, &binding.capability, limits);
            out.push_str("            ");
            push_sanitized_rust_ident(&mut out, port_name);
            let _ = write!(
                out,
                ": SimHostAdapter::new(seed, \"{port_name}\", \"{}\", \"{}\", {timeout_ms}, {max_retries}, \"",
                binding.capability,
                binding.zone.as_str()
            );
            push_endpoint_env_var(&mut out, port_name);
            out.push_str("\"),\n");
        }
        out.push_str(
            "        }
",
        );
        out.push_str(
            "    }

",
        );
    } else if is_no_std {
        out.push_str(
            "    /// Constructs the `#![no_std]` embedded host composition root.
",
        );
        out.push_str(
            "    pub const fn bind_all() -> Self {
",
        );
        out.push_str(
            "        Self {
",
        );
        for (port_name, binding) in active_bindings {
            let timeout_ms = adapter_timeout_ms(binding.zone, &binding.capability, limits);
            let max_retries = adapter_max_retries(binding.zone, &binding.capability, limits);
            out.push_str("            ");
            push_sanitized_rust_ident(&mut out, port_name);
            let _ = write!(
                out,
                ": {} {{ port_name: \"{port_name}\", capability: \"{}\", adapter_crate: \"{}\", zone: \"{}\", timeout_ms: {timeout_ms}, max_retries: {max_retries}, draining: false, endpoint_env_var: \"",
                binding.adapter_type,
                binding.capability,
                binding.adapter_crate,
                binding.zone.as_str()
            );
            push_endpoint_env_var(&mut out, port_name);
            out.push_str("\" },\n");
        }
        out.push_str(
            "        }
",
        );
        out.push_str(
            "    }

",
        );
    } else {
        out.push_str("    /// Constructs the production host composition root, reading each port's `endpoint_env_var` via `std::env::var`.
");
        out.push_str(
            "    pub fn bind_all() -> Self {
",
        );
        out.push_str(
            "        Self {
",
        );
        for (port_name, binding) in active_bindings {
            let timeout_ms = adapter_timeout_ms(binding.zone, &binding.capability, limits);
            let max_retries = adapter_max_retries(binding.zone, &binding.capability, limits);
            out.push_str("            ");
            push_sanitized_rust_ident(&mut out, port_name);
            let _ = write!(
                out,
                ": {} {{ port_name: \"{port_name}\", capability: \"{}\", adapter_crate: \"{}\", zone: \"{}\", timeout_ms: {timeout_ms}, max_retries: {max_retries}, draining: false, endpoint_env_var: \"",
                binding.adapter_type,
                binding.capability,
                binding.adapter_crate,
                binding.zone.as_str()
            );
            push_endpoint_env_var(&mut out, port_name);
            out.push_str("\", resolved_endpoint: std::env::var(\"");
            push_endpoint_env_var(&mut out, port_name);
            out.push_str("\").ok() },\n");
        }
        out.push_str(
            "        }
",
        );
        out.push_str(
            "    }

",
        );

        out.push_str("    /// Constructs and fail-closed validates all `ZoneC` host endpoints via `std::env::var(endpoint_env_var)`.
");
        out.push_str(
            "    pub fn bind_from_env() -> Result<Self, &'static str> {
",
        );
        out.push_str(
            "        let root = Self::bind_all();
",
        );
        for (port_name, binding) in active_bindings {
            if binding.zone == PortZone::ZoneC {
                out.push_str("        let _ = root.");
                push_sanitized_rust_ident(&mut out, port_name);
                out.push_str(".resolve_endpoint()?;\n");
            }
        }
        out.push_str(
            "        Ok(root)
",
        );
        out.push_str(
            "    }

",
        );
    }

    let total_ports = active_bindings.len();
    out.push_str(
        "    /// Aggregates deterministic health checks across all bound host adapters.
",
    );
    out.push_str(
        "    pub fn health_summary(&self) -> HealthSummary {
",
    );
    if active_bindings.is_empty() {
        out.push_str(
            "        HealthSummary {
",
        );
        out.push_str(
            "            total_ports: 0,
",
        );
        out.push_str(
            "            healthy_ports: 0,
",
        );
        out.push_str(
            "            draining_ports: 0,
",
        );
        out.push_str(
            "            unhealthy_ports: 0,
",
        );
        out.push_str(
            "        }
",
        );
    } else {
        out.push_str(
            "        let mut healthy_ports: usize = 0;
",
        );
        out.push_str(
            "        let mut draining_ports: usize = 0;
",
        );
        out.push_str(
            "        let mut unhealthy_ports: usize = 0;
",
        );
        for port_name in active_bindings.keys() {
            out.push_str("        if self.");
            push_sanitized_rust_ident(&mut out, port_name);
            out.push_str(".draining {\n");
            out.push_str("            draining_ports += 1;\n");
            out.push_str("        } else if HostPortAdapter::health_check(&self.");
            push_sanitized_rust_ident(&mut out, port_name);
            out.push_str(").is_ok() {\n");
            out.push_str("            healthy_ports += 1;\n");
            out.push_str("        } else {\n");
            out.push_str("            unhealthy_ports += 1;\n");
            out.push_str("        }\n");
        }
        out.push_str("        HealthSummary {\n");
        let _ = writeln!(out, "            total_ports: {total_ports},");
        out.push_str(
            "            healthy_ports,
",
        );
        out.push_str(
            "            draining_ports,
",
        );
        out.push_str(
            "            unhealthy_ports,
",
        );
        out.push_str(
            "        }
",
        );
    }
    out.push_str(
        "    }

",
    );

    out.push_str(
        "    /// Initiates deterministic drain across all bound host adapters in canonical order.
",
    );
    out.push_str(
        "    pub fn graceful_shutdown(&mut self) -> ShutdownReport {
",
    );
    if active_bindings.is_empty() {
        out.push_str(
            "        ShutdownReport {
",
        );
        out.push_str(
            "            total_ports: 0,
",
        );
        out.push_str(
            "            drained_ports: 0,
",
        );
        out.push_str(
            "        }
",
        );
    } else {
        out.push_str(
            "        let mut drained_ports: usize = 0;
",
        );
        for port_name in active_bindings.keys() {
            out.push_str("        HostPortAdapter::begin_drain(&mut self.");
            push_sanitized_rust_ident(&mut out, port_name);
            out.push_str(");\n");
            out.push_str("        if self.");
            push_sanitized_rust_ident(&mut out, port_name);
            out.push_str(".draining {\n");
            out.push_str("            drained_ports += 1;\n");
            out.push_str("        }\n");
        }
        out.push_str("        ShutdownReport {\n");
        let _ = writeln!(out, "            total_ports: {total_ports},");
        out.push_str(
            "            drained_ports,
",
        );
        out.push_str(
            "        }
",
        );
    }
    out.push_str(
        "    }
",
    );
    out.push_str(
        "}
",
    );

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_wheels_table_has_exactly_34_unique_capabilities() {
        assert_eq!(ONE_BEST_DEFAULT_WHEELS.len(), 34);

        let mut seen = BTreeSet::new();
        for spec in &ONE_BEST_DEFAULT_WHEELS {
            assert!(
                spec.capability.starts_with("std."),
                "capability must start with std.: {}",
                spec.capability
            );
            assert!(
                seen.insert(spec.capability),
                "duplicate capability in ONE_BEST_DEFAULT_WHEELS: {}",
                spec.capability
            );
            assert!(!spec.crate_name.is_empty());
            assert!(!spec.crate_version.is_empty());
            assert!(!spec.adapter_type.is_empty());
        }

        // Verify key authoritative mappings from SPEC-M6.
        assert_eq!(
            lookup_default_wheel("std.http").unwrap().crate_name,
            "reqwest"
        );
        assert_eq!(lookup_default_wheel("std.db").unwrap().crate_name, "sqlx");
        assert_eq!(lookup_default_wheel("std.time").unwrap().crate_name, "jiff");
        assert_eq!(
            lookup_default_wheel("std.decimal").unwrap().crate_name,
            "rust_decimal"
        );
        assert_eq!(
            lookup_default_wheel("std.crypto").unwrap().crate_name,
            "blake3"
        );
        assert_eq!(
            lookup_default_wheel("std.codec").unwrap().crate_name,
            "ciborium"
        );
    }

    #[test]
    fn coherence_rejects_missing_binding() {
        let mut manifest = GiftManifest::new("orders-svc", "0.1.0", TargetProfile::Server);
        assert!(manifest.bind_default("std.http"));

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
        ];

        let errs = verify_port_coherence(&manifest, &required).unwrap_err();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_M6_MISSING_BINDING);
        assert!(matches!(
            &errs[0],
            CoherenceError::MissingBinding { port_name, .. } if port_name == "std.db"
        ));
    }

    #[test]
    fn coherence_rejects_duplicate_bindings_and_duplicate_requirements() {
        let mut manifest = GiftManifest::new("dup-svc", "0.1.0", TargetProfile::Server);
        let b1 = PortBinding::from_default_wheel("std.http").unwrap();
        let b2 = PortBinding::from_default_wheel("std.http").unwrap();
        manifest.bind_port("http_primary", b1);
        manifest.bind_port("http_secondary", b2);

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        ];

        let errs = verify_port_coherence(&manifest, &required).unwrap_err();
        assert!(errs.iter().any(|e| e.code() == ERR_M6_DUPLICATE_BINDING));
        assert!(
            errs.iter()
                .any(|e| e.code() == ERR_M6_DUPLICATE_REQUIRED_PORT)
        );
    }

    #[test]
    fn coherence_rejects_illegal_cross_zone_escalation_and_spoofing() {
        // Case 1: ZoneA caller trying to bind ZoneC std.db.
        let mut manifest = GiftManifest::new("zone-check", "0.1.0", TargetProfile::Server);
        assert!(manifest.bind_default("std.db"));

        let required = vec![RequiredPort::new("std.db", "std.db", PortZone::ZoneA)];
        let errs = verify_port_coherence(&manifest, &required).unwrap_err();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_M6_CROSS_ZONE_VIOLATION);

        // Case 2: Spoofing std.http binding zone down to ZoneA.
        let mut spoofed_manifest = GiftManifest::new("spoof-check", "0.1.0", TargetProfile::Server);
        let mut http_binding = PortBinding::from_default_wheel("std.http").unwrap();
        http_binding.zone = PortZone::ZoneA;
        spoofed_manifest.bind_port("std.http", http_binding);

        let required_zone_c = vec![RequiredPort::new("std.http", "std.http", PortZone::ZoneC)];
        let spoof_errs = verify_port_coherence(&spoofed_manifest, &required_zone_c).unwrap_err();
        assert_eq!(spoof_errs.len(), 1);
        assert_eq!(spoof_errs[0].code(), ERR_M6_CROSS_ZONE_VIOLATION);
    }

    #[test]
    fn coherence_rejects_embedded_incompatible_std_wheel() {
        let mut manifest = GiftManifest::new("mcu-node", "0.1.0", TargetProfile::Embedded);
        assert!(manifest.bind_default("std.db"));

        let required = vec![RequiredPort::new("std.db", "std.db", PortZone::ZoneC)];
        let errs = verify_port_coherence(&manifest, &required).unwrap_err();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_M6_PROFILE_INCOMPATIBLE);
    }

    #[test]
    fn generate_server_workspace_is_deterministic_and_pruned() {
        let mut manifest = GiftManifest::new("payments-core", "1.2.3", TargetProfile::Server);
        assert!(manifest.bind_default("std.http"));
        assert!(manifest.bind_default("std.db"));
        assert!(manifest.bind_default("std.decimal"));
        // Unused binding should be pruned from generated Cargo.toml.
        assert!(manifest.bind_default("std.search"));

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
            RequiredPort::new("std.decimal", "std.decimal", PortZone::ZoneA),
        ];

        let root_a = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
        let root_b = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
        assert_eq!(root_a, root_b);
        assert_eq!(root_a.cargo_toml_path, HIDDEN_CARGO_TOML_PATH);
        assert_eq!(root_a.host_bind_path, HIDDEN_HOST_BIND_PATH);
        assert!(root_a.cargo_toml.contains("reqwest = { version = \"0.12\""));
        assert!(root_a.cargo_toml.contains("sqlx = { version = \"0.8\""));
        assert!(
            root_a
                .cargo_toml
                .contains("rust_decimal = { version = \"1.36\"")
        );
        assert!(!root_a.cargo_toml.contains("tantivy"));
        assert!(
            root_a
                .host_bind_rs
                .contains("pub struct ReqwestHttpAdapter")
        );
        assert!(root_a.host_bind_rs.contains("pub struct SqlxDbAdapter"));
        assert!(
            root_a.host_bind_rs.contains("pub fn bind_all")
                || root_a.host_bind_rs.contains("pub const fn bind_all")
        );
        assert!(!root_a.host_bind_rs.contains("SimHostAdapter"));
        assert_eq!(root_a.content_blake3.len(), 64);
    }

    #[test]
    fn generate_dst_workspace_switches_all_ports_to_sim_host_adapter() {
        let mut manifest = GiftManifest::new("payments-dst", "0.1.0", TargetProfile::Dst);
        assert!(manifest.bind_default("std.http"));
        assert!(manifest.bind_default("std.db"));
        assert!(manifest.bind_default("std.time"));

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
            RequiredPort::new("std.time", "std.time", PortZone::ZoneB),
        ];

        let build_root = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
        assert_eq!(build_root.profile, TargetProfile::Dst);
        assert!(build_root.cargo_toml.contains(SIM_HOST_RUNTIME_CRATE));
        assert!(!build_root.cargo_toml.contains("reqwest"));
        assert!(!build_root.cargo_toml.contains("sqlx"));
        assert!(
            build_root
                .host_bind_rs
                .contains("pub struct SimHostAdapter")
        );
        assert!(
            build_root
                .host_bind_rs
                .contains("pub const fn bind_deterministic(seed: u64) -> Self")
        );
        assert!(
            build_root
                .host_bind_rs
                .contains("(\"std.http\", \"std.http\", \"SimHostAdapter\")")
        );
        assert!(
            build_root
                .host_bind_rs
                .contains("(\"std.db\", \"std.db\", \"SimHostAdapter\")")
        );
    }

    #[test]
    fn generate_embedded_and_wasm_profiles_emit_expected_headers() {
        let mut embedded = GiftManifest::new("sensor-fw", "0.1.0", TargetProfile::Embedded);
        assert!(embedded.bind_default("std.crypto"));
        assert!(embedded.bind_default("std.mem"));

        let req_emb = vec![
            RequiredPort::new("std.crypto", "std.crypto", PortZone::ZoneA),
            RequiredPort::new("std.mem", "std.mem", PortZone::ZoneA),
        ];
        let emb_root = generate_hidden_cargo_workspace(&embedded, &req_emb).unwrap();
        assert!(emb_root.host_bind_rs.contains("#![no_std]"));
        assert!(emb_root.cargo_toml.contains("panic = \"abort\""));

        let mut wasm = GiftManifest::new("client-validator", "0.1.0", TargetProfile::Wasm);
        assert!(wasm.bind_default("std.codec"));
        let req_wasm = vec![RequiredPort::new("std.codec", "std.codec", PortZone::ZoneB)];
        let wasm_root = generate_hidden_cargo_workspace(&wasm, &req_wasm).unwrap();
        assert!(wasm_root.cargo_toml.contains("lto = \"fat\""));
        assert!(wasm_root.cargo_toml.contains("strip = \"symbols\""));
    }

    #[test]
    fn manifest_json_roundtrip_preserves_order_and_fields() {
        let mut manifest = GiftManifest::new("roundtrip-app", "0.2.0", TargetProfile::Server);
        assert!(manifest.bind_default("std.time"));
        assert!(manifest.bind_default("std.crypto"));

        let json = serde_json::to_string(&manifest).unwrap();
        let decoded: GiftManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(manifest, decoded);
    }

    #[test]
    fn emitted_host_bind_includes_trait_health_config_and_graceful_shutdown() {
        let mut manifest = GiftManifest::new("ledger-api", "1.0.0", TargetProfile::Server);
        assert!(manifest.bind_default("std.http"));
        assert!(manifest.bind_default("std.db"));
        assert!(manifest.bind_default("std.decimal"));

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
            RequiredPort::new("std.decimal", "std.decimal", PortZone::ZoneA),
        ];

        let root = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
        let src = &root.host_bind_rs;

        // Trait definition with all required methods.
        assert!(src.contains("pub trait HostPortAdapter"));
        assert!(src.contains("fn port_name(&self) -> &'static str;"));
        assert!(src.contains("fn capability(&self) -> &'static str;"));
        assert!(src.contains("fn health_check(&self) -> Result<(), &'static str>;"));
        assert!(src.contains("fn timeout_ms(&self) -> u64;"));
        assert!(src.contains("fn max_retries(&self) -> u8;"));
        assert!(src.contains("fn begin_drain(&mut self);"));

        // Adapter trait implementations and deterministic config fields.
        assert!(src.contains("impl HostPortAdapter for ReqwestHttpAdapter"));
        assert!(src.contains("impl HostPortAdapter for SqlxDbAdapter"));
        assert!(src.contains("impl HostPortAdapter for RustDecimalAdapter"));
        assert!(src.contains("pub timeout_ms: u64,"));
        assert!(src.contains("pub max_retries: u8,"));
        assert!(src.contains("pub draining: bool,"));
        assert!(src.contains("pub endpoint_env_var: &'static str,"));
        assert!(src.contains("timeout_ms: 10000, max_retries: 3, draining: false, endpoint_env_var: \"GIFT_PORT_STD_HTTP_ENDPOINT\""));
        assert!(src.contains("timeout_ms: 5000, max_retries: 3, draining: false, endpoint_env_var: \"GIFT_PORT_STD_DB_ENDPOINT\""));
        assert!(src.contains("timeout_ms: 0, max_retries: 0, draining: false, endpoint_env_var: \"GIFT_PORT_STD_DECIMAL_ENDPOINT\""));

        // CompositionRoot coordinator alias, health_summary(), and graceful_shutdown().
        assert!(src.contains("pub type CompositionRoot = HostCompositionRoot;"));
        assert!(src.contains("pub fn health_summary(&self) -> HealthSummary"));
        assert!(src.contains("pub fn graceful_shutdown(&mut self) -> ShutdownReport"));
        assert!(src.contains("HostPortAdapter::health_check(&self.std_http)"));
        assert!(src.contains("HostPortAdapter::begin_drain(&mut self.std_db)"));
    }

    #[test]
    fn emitted_dst_and_embedded_host_bind_wire_trait_and_no_std_shutdown() {
        let mut dst_manifest = GiftManifest::new("sim-node", "0.1.0", TargetProfile::Dst);
        assert!(dst_manifest.bind_default("std.http"));
        let dst_req = vec![RequiredPort::new("std.http", "std.http", PortZone::ZoneC)];
        let dst_root = generate_hidden_cargo_workspace(&dst_manifest, &dst_req).unwrap();
        assert!(
            dst_root
                .host_bind_rs
                .contains("impl HostPortAdapter for SimHostAdapter")
        );
        assert!(
            dst_root
                .host_bind_rs
                .contains("pub fn health_summary(&self) -> HealthSummary")
        );
        assert!(
            dst_root
                .host_bind_rs
                .contains("pub fn graceful_shutdown(&mut self) -> ShutdownReport")
        );
        assert!(
            dst_root
                .host_bind_rs
                .contains("GIFT_PORT_STD_HTTP_ENDPOINT")
        );

        let mut emb_manifest = GiftManifest::new("mcu-node", "0.1.0", TargetProfile::Embedded);
        assert!(emb_manifest.bind_default("std.crypto"));
        let emb_req = vec![RequiredPort::new(
            "std.crypto",
            "std.crypto",
            PortZone::ZoneA,
        )];
        let emb_root = generate_hidden_cargo_workspace(&emb_manifest, &emb_req).unwrap();
        assert!(emb_root.host_bind_rs.contains("#![no_std]"));
        assert!(emb_root.host_bind_rs.contains("pub trait HostPortAdapter"));
        assert!(
            emb_root
                .host_bind_rs
                .contains("pub fn health_summary(&self) -> HealthSummary")
        );
        assert!(
            emb_root
                .host_bind_rs
                .contains("pub fn graceful_shutdown(&mut self) -> ShutdownReport")
        );
        assert!(!emb_root.host_bind_rs.contains("std::"));
    }

    #[test]
    fn default_wheels_align_100_percent_with_canonical_34_std_modules() {
        const EXPECTED_34_STD_MODULES: [&str; 34] = [
            "std.ai",
            "std.analytics",
            "std.auth",
            "std.bytes",
            "std.cdc",
            "std.codec",
            "std.collections",
            "std.core",
            "std.cps",
            "std.cron",
            "std.crypto",
            "std.db",
            "std.decimal",
            "std.env",
            "std.events",
            "std.ffi",
            "std.http",
            "std.math",
            "std.mem",
            "std.net",
            "std.observe",
            "std.reconcile",
            "std.saga",
            "std.search",
            "std.security",
            "std.simd",
            "std.stream",
            "std.sync",
            "std.task",
            "std.test",
            "std.text",
            "std.time",
            "std.ui",
            "std.units",
        ];

        for module in EXPECTED_34_STD_MODULES {
            assert!(
                lookup_default_wheel(module).is_some(),
                "canonical std module `{module}` missing from ONE_BEST_DEFAULT_WHEELS"
            );
        }

        for drifted in [
            "std.bounded",
            "std.float",
            "std.http_server",
            "std.grpc",
            "std.tls",
            "std.io",
            "std.cache",
            "std.ledger",
            "std.governance",
            "std.flags",
            "std.obs",
        ] {
            assert!(
                lookup_default_wheel(drifted).is_none(),
                "drifted non-existent module `{drifted}` must not exist in ONE_BEST_DEFAULT_WHEELS"
            );
        }
    }

    #[test]
    fn emitted_server_host_bind_reads_env_vars_and_implements_port_traits() {
        let mut manifest = GiftManifest::new("ledger-host", "1.0.0", TargetProfile::Server);
        assert!(manifest.bind_default("std.http"));
        assert!(manifest.bind_default("std.db"));
        assert!(manifest.bind_default("std.time"));

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
            RequiredPort::new("std.time", "std.time", PortZone::ZoneB),
        ];

        let root = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
        let src = &root.host_bind_rs;

        assert!(src.contains("std::env::var(\"GIFT_PORT_STD_HTTP_ENDPOINT\").ok()"));
        assert!(src.contains("std::env::var(\"GIFT_PORT_STD_DB_ENDPOINT\").ok()"));
        assert!(src.contains("std::env::var(self.endpoint_env_var)"));
        assert!(src.contains("pub fn bind_from_env() -> Result<Self, &'static str>"));
        assert!(src.contains("pub fn resolve_endpoint(&self) -> Result<&str, &'static str>"));
        assert!(src.contains("pub trait DbPort"));
        assert!(src.contains("impl DbPort for SqlxDbAdapter"));
        assert!(src.contains("fn commit_idempotent(&self, payload: &str)"));
        assert!(src.contains("pub trait HttpTransportPort"));
        assert!(src.contains("impl HttpTransportPort for ReqwestHttpAdapter"));
        assert!(src.contains("pub trait MonotonicClockPort"));
        assert!(src.contains("impl MonotonicClockPort for JiffClockAdapter"));
    }

    #[test]
    fn composition_root_respects_custom_ops_runtime_limits_and_k8s_grace_gate() {
        let mut manifest = GiftManifest::new("ops-param-host", "1.0.0", TargetProfile::Server);
        assert!(manifest.bind_default("std.http"));
        assert!(manifest.bind_default("std.db"));

        let required = vec![
            RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
            RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
        ];

        let mut custom_limits = OpsRuntimeLimits::default();
        custom_limits.adapter_timeout_zone_c_net_ms = 12_500;
        custom_limits.adapter_timeout_zone_c_db_ms = 7_500;
        custom_limits.adapter_max_retries_zone_c_io = 5;

        let root =
            generate_hidden_cargo_workspace_with_limits(&manifest, &required, &custom_limits)
                .expect("valid custom OpsRuntimeLimits must succeed");
        assert!(root.host_bind_rs.contains("timeout_ms: 12500, max_retries: 5"));
        assert!(root.host_bind_rs.contains("timeout_ms: 7500, max_retries: 5"));

        // Violating Class 1 K8s graceful shutdown budget must fail closed.
        let mut bad_limits = custom_limits;
        bad_limits.k8s_termination_grace_secs = 20;
        let errs = generate_hidden_cargo_workspace_with_limits(&manifest, &required, &bad_limits)
            .expect_err("invalid K8s grace budget must be rejected");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_M6_INVALID_MANIFEST);
    }
}
