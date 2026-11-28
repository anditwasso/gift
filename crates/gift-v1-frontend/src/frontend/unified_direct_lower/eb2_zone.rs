//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::diagnostic_catalog_ssot::{ERR_E_EFF_CORE_M0_IMPURE, ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A};

// ============================================================================
// EB-2 Three-Zone Execution Routing (ADR-072 / ADR-073)
// ============================================================================

/// EB-2 hybrid bootstrap three-zone execution classification (aligned with ADR-072 / ADR-073).
///
/// Variant ordering strictly follows the inward one-way dependency order: `ZoneACoreM0 < ZoneBDistM2 < ZoneCAppHost`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Eb2ExecutionZone {
    /// Zone A (`core_m0` / Rust-0): deterministic pure kernel with no dynamic heap, no IO, bounded recursion, and no host FFI.
    ZoneACoreM0,
    /// Zone B (`dist_m2` / Safe Std Rust): dynamic heap, complex algorithms, and distributed orchestration with async/effect isolation and zero host FFI contamination.
    ZoneBDistM2,
    /// Zone C (`app_host` / Host Rust quarantine): host FFI isolation boundary; Zone A and Zone B must never depend on it.
    ZoneCAppHost,
}

impl Eb2ExecutionZone {
    /// Returns whether `self` is permitted to depend on `target` under the EB-2 one-way boundary.
    ///
    /// Valid dependency flow is strictly inward: `ZoneCAppHost -> ZoneBDistM2 -> ZoneACoreM0`.
    pub const fn can_depend_on(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::ZoneACoreM0, Self::ZoneACoreM0)
                | (Self::ZoneBDistM2, Self::ZoneACoreM0 | Self::ZoneBDistM2)
                | (
                    Self::ZoneCAppHost,
                    Self::ZoneACoreM0 | Self::ZoneBDistM2 | Self::ZoneCAppHost
                )
        )
    }

    /// Returns whether this zone is inside the Zone C host FFI physical isolation boundary.
    pub const fn is_zone_c_isolated(self) -> bool {
        matches!(self, Self::ZoneCAppHost)
    }

    /// Returns whether this zone enforces Zone A (`Rust-0`) purity, no-IO, and bounded-recursion rules.
    pub const fn requires_rust0_purity(self) -> bool {
        matches!(self, Self::ZoneACoreM0)
    }

    /// Returns whether this zone permits safe `std` dynamic heap allocation (Zone B / Zone C).
    pub const fn allows_safe_std_heap(self) -> bool {
        !matches!(self, Self::ZoneACoreM0)
    }

    /// Returns whether raw host async/effect runtimes (e.g. `tokio::`) are forbidden and must be isolated.
    pub const fn requires_async_effect_isolation(self) -> bool {
        !matches!(self, Self::ZoneCAppHost)
    }

    /// Returns whether `Untrusted<T>` values originating from Zone C must pass explicit `validate()` before entry.
    pub const fn requires_untrusted_taint_validation(self) -> bool {
        !matches!(self, Self::ZoneCAppHost)
    }

    /// Returns the canonical `docs/spec/ref/diagnostics.json` error code if a dependency from `self`
    /// onto `target` violates the EB-2 one-way 3-Zone boundary, or `None` when permitted.
    pub const fn dependency_violation_code(self, target: Self) -> Option<&'static str> {
        if self.can_depend_on(target) {
            None
        } else if matches!(target, Self::ZoneCAppHost) {
            Some(ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A)
        } else {
            Some(ERR_E_EFF_CORE_M0_IMPURE)
        }
    }
}

/// Classifies the target execution zone per ADR-073's EB-2 three-zone contract based on heap and host FFI usage.
///
///
///   Pure kernel (`!has_dynamic_heap && !uses_host_ffi`) -> [`Eb2ExecutionZone::ZoneACoreM0`]
///
///   Dynamic heap / algorithms / orchestration (`has_dynamic_heap && !uses_host_ffi`) -> [`Eb2ExecutionZone::ZoneBDistM2`]
///
///   Host FFI (`uses_host_ffi`, regardless of dynamic heap usage) -> [`Eb2ExecutionZone::ZoneCAppHost`]
pub fn classify_eb2_zone(has_dynamic_heap: bool, uses_host_ffi: bool) -> Eb2ExecutionZone {
    if uses_host_ffi {
        Eb2ExecutionZone::ZoneCAppHost
    } else if has_dynamic_heap {
        Eb2ExecutionZone::ZoneBDistM2
    } else {
        Eb2ExecutionZone::ZoneACoreM0
    }
}
