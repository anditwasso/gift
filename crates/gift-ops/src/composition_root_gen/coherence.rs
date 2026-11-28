//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::{
    GiftManifest, PortBinding, PortZone, RequiredPort, TargetProfile, lookup_default_wheel,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Stable diagnostic codes for composition-root coherence checks.
pub const ERR_M6_INVALID_MANIFEST: &str = "E-M6-INVALID-MANIFEST";
pub const ERR_M6_MISSING_BINDING: &str = "E-M6-MISSING-BINDING";
pub const ERR_M6_DUPLICATE_BINDING: &str = "E-M6-DUPLICATE-BINDING";
pub const ERR_M6_DUPLICATE_REQUIRED_PORT: &str = "E-M6-DUPLICATE-REQUIRED-PORT";
pub const ERR_M6_CROSS_ZONE_VIOLATION: &str = "E-M6-CROSS-ZONE-VIOLATION";
pub const ERR_M6_PROFILE_INCOMPATIBLE: &str = "E-M6-PROFILE-INCOMPATIBLE";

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
