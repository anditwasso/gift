//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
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

mod cargo_gen;
mod coherence;
mod default_wheels;
mod host_bind_gen;
mod manifest;
mod port_traits;
#[cfg(test)]
mod tests;

pub use crate::control_plane_rt::OpsRuntimeLimits;
pub use cargo_gen::{
    GeneratedBuildRoot, generate_hidden_cargo_workspace,
    generate_hidden_cargo_workspace_with_limits,
};
pub use coherence::{
    CoherenceError, ERR_M6_CROSS_ZONE_VIOLATION, ERR_M6_DUPLICATE_BINDING,
    ERR_M6_DUPLICATE_REQUIRED_PORT, ERR_M6_INVALID_MANIFEST, ERR_M6_MISSING_BINDING,
    ERR_M6_PROFILE_INCOMPATIBLE, verify_port_coherence,
};
pub use default_wheels::{ONE_BEST_DEFAULT_WHEELS, lookup_default_wheel};
pub use manifest::{
    DefaultWheelSpec, GiftManifest, PortBinding, PortZone, RequiredPort, TargetProfile,
};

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
