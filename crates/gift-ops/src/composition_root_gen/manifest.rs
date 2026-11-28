//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::lookup_default_wheel;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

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
