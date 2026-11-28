//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

// ============================================================================
// EB-2 Three-Zone Execution Routing (ADR-072 / ADR-073)
// ============================================================================

/// EB-2 hybrid bootstrap three-zone execution classification (aligned with ADR-072 / ADR-073).
///
/// Variant ordering strictly follows the inward one-way dependency order: `ZoneACoreM0 < ZoneBDistM2 < ZoneCAppHost`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Eb2ExecutionZone {
    /// Zone A (`core_m0`): deterministic pure kernel with no dynamic heap and no host FFI.
    ZoneACoreM0,
    /// Zone B (`dist_m2`): dynamic heap, complex algorithms, and distributed orchestration with zero host FFI contamination.
    ZoneBDistM2,
    /// Zone C (`app_host`): host FFI isolation boundary; Zone A and Zone B must never depend on it.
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

