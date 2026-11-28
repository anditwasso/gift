//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Crate Topology Planner for Gift P-1 Rust-0 Emission.
//!
//! Decides whether a Gift module emits as a standalone `#![no_std]`-first
//! single crate (`SingleCrate`) or upgrades to a 3-zone hexagonal Cargo
//! workspace (`ThreeZoneHexagonalWorkspace`) when IO ports, Zone B workflows,
//! or Zone C adapters are present and `limits.auto_upgrade_workspace_on_io_ports`
//! is enabled.

use crate::rust0_crate_emitter::{
    CrateEmitConfig, EmittedRustCrate, emit_publishable_rust0_crate,
};
use crate::workspace_manifest::Rust0ArchitectureLimits;

/// Input descriptor for planning Rust-0 crate vs workspace topology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateTopologyInput {
    pub package_name: String,
    pub has_io_ports: bool,
    pub has_zone_c_adapters: bool,
    pub has_zone_b_workflows: bool,
    pub rust0_core_body: String,
}

/// Planned Cargo topology kind for emitted Rust-0 artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedTopologyKind {
    /// Standalone single Rust 2024 crate (pure Zone A default).
    SingleCrate,
    /// Three-zone hexagonal Cargo workspace (`core` / `workflows` / `adapters`).
    ThreeZoneHexagonalWorkspace,
}

/// Deterministic topology decision emitted by [`plan_rust0_crate_topology`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyPlan {
    pub kind: PlannedTopologyKind,
    pub reason: String,
    pub enforces_no_std_core: bool,
}

/// Plans whether the given Gift module should emit as a `SingleCrate` or upgrade
/// to a `ThreeZoneHexagonalWorkspace`.
///
/// Pure Zone A modules (no IO ports, no Zone B workflows, no Zone C adapters)
/// always stay `SingleCrate`. When any boundary layer is present and
/// `limits.auto_upgrade_workspace_on_io_ports` is `true`, upgrades to
/// `ThreeZoneHexagonalWorkspace` while keeping `enforces_no_std_core = true`.
#[must_use]
pub fn plan_rust0_crate_topology(
    input: &CrateTopologyInput,
    limits: &Rust0ArchitectureLimits,
) -> TopologyPlan {
    let mut triggers: Vec<&'static str> = Vec::new();
    if input.has_io_ports {
        triggers.push("io_ports");
    }
    if input.has_zone_b_workflows {
        triggers.push("zone_b_workflows");
    }
    if input.has_zone_c_adapters {
        triggers.push("zone_c_adapters");
    }

    if triggers.is_empty() {
        return TopologyPlan {
            kind: PlannedTopologyKind::SingleCrate,
            reason: String::from(
                "pure Zone A core with no IO ports, Zone B workflows, or Zone C adapters",
            ),
            enforces_no_std_core: true,
        };
    }

    let trigger_list = triggers.join(", ");
    if limits.auto_upgrade_workspace_on_io_ports {
        TopologyPlan {
            kind: PlannedTopologyKind::ThreeZoneHexagonalWorkspace,
            reason: format!(
                "upgraded to 3-zone hexagonal workspace due to boundary layers: {trigger_list}"
            ),
            enforces_no_std_core: true,
        }
    } else {
        TopologyPlan {
            kind: PlannedTopologyKind::SingleCrate,
            reason: format!(
                "retained single crate despite boundary layers ({trigger_list}) because auto_upgrade_workspace_on_io_ports is disabled"
            ),
            enforces_no_std_core: true,
        }
    }
}

/// Emits a standalone publishable Rust 2024 `#![no_std]`-default crate from a
/// [`CrateTopologyInput`] via [`emit_publishable_rust0_crate`].
///
/// # Errors
/// Propagates validation errors from [`emit_publishable_rust0_crate`] when
/// `package_name` or `rust0_core_body` violates Cargo/Rust-0 rules.
pub fn emit_single_crate_from_plan(input: &CrateTopologyInput) -> Result<EmittedRustCrate, String> {
    let mut config = CrateEmitConfig::new(input.package_name.clone());
    config.no_std_default = true;
    emit_publishable_rust0_crate(&config, &input.rust0_core_body)
}
