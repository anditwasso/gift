// SPDX-License-Identifier: MPL-2.0
//! Minimal Version Selection (MVS), `GFCAS2-Pkg` content-addressed lockfile,
//! supply-chain Effect Manifest gate, and offline sysroot manager.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::hash::sha256;

/// Semantic version triple (`major.minor.patch`) used by MVS resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    /// Constructs a semantic version from `major`, `minor`, and `patch` components.
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Package registry entry describing version, source digest, dependencies, and effect capabilities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSpec {
    pub name: String,
    pub version: SemVer,
    pub source_hash: [u8; 32],
    pub deps: Vec<(String, SemVer)>,
    /// Declared effect capabilities (e.g. `"port Net"`, `"port Fs"`).
    pub declared_effects: BTreeSet<String>,
}

/// Failure modes returned by Minimal Version Selection and effect-manifest checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkgError {
    UnauthorizedEffect { pkg: String, effect: String },
    MajorVersionDiamondConflict { pkg: String, v1: SemVer, v2: SemVer },
    MissingPackage(String),
}

/// Runs two-phase Minimal Version Selection (MVS) with cycle guarding.
///
/// Phase 1 computes the max-minimum version per `(name, major)`; Phase 2 walks reachable
/// dependencies, pruning orphans, detecting major-version diamond conflicts, and enforcing
/// `allowed_effects`.
///
/// # Errors
/// Returns [`PkgError::MissingPackage`] if a required `(name, major)` dependency has no matching
/// candidate in `registry`, [`PkgError::MajorVersionDiamondConflict`] if two incompatible major
/// versions of the same package are reachable, or [`PkgError::UnauthorizedEffect`] if any
/// selected package declares an effect outside `allowed_effects`.
pub fn resolve_mvs(
    root_deps: &[(String, SemVer)],
    registry: &[PackageSpec],
    allowed_effects: &BTreeSet<String>,
) -> Result<BTreeMap<String, PackageSpec>, PkgError> {
    let mut phase1: BTreeMap<(String, u32), PackageSpec> = BTreeMap::new();
    let mut expanded: BTreeSet<(String, SemVer)> = BTreeSet::new();
    let mut worklist = root_deps.to_vec();

    while let Some((name, min_ver)) = worklist.pop() {
        let candidate = registry
            .iter()
            .filter(|p| p.name == name && p.version.major == min_ver.major && p.version >= min_ver)
            .min_by_key(|p| p.version)
            .cloned()
            .ok_or_else(|| PkgError::MissingPackage(name.clone()))?;
        let key = (name, candidate.version.major);
        if phase1
            .get(&key)
            .is_some_and(|e| candidate.version <= e.version)
        {
            continue;
        }
        if expanded.insert((candidate.name.clone(), candidate.version)) {
            worklist.extend(candidate.deps.iter().cloned());
        }
        phase1.insert(key, candidate);
    }

    let mut final_selected: BTreeMap<String, PackageSpec> = BTreeMap::new();
    let mut visited: BTreeSet<(String, u32)> = BTreeSet::new();
    let mut queue: Vec<_> = root_deps
        .iter()
        .map(|(n, v)| (n.clone(), v.major))
        .collect();

    while let Some((name, major)) = queue.pop() {
        let key = (name.clone(), major);
        if !visited.insert(key.clone()) {
            continue;
        }
        let pkg = phase1
            .get(&key)
            .cloned()
            .ok_or_else(|| PkgError::MissingPackage(name.clone()))?;
        if let Some(existing) = final_selected.get(&name)
            && existing.version.major != pkg.version.major
        {
            return Err(PkgError::MajorVersionDiamondConflict {
                pkg: name,
                v1: existing.version,
                v2: pkg.version,
            });
        }
        if let Some(eff) = pkg
            .declared_effects
            .iter()
            .find(|e| !allowed_effects.contains(*e))
        {
            return Err(PkgError::UnauthorizedEffect {
                pkg: pkg.name.clone(),
                effect: eff.clone(),
            });
        }
        queue.extend(
            pkg.deps
                .iter()
                .map(|(n, v)| (n.clone(), v.major))
                .filter(|k| !visited.contains(k)),
        );
        final_selected.insert(name, pkg);
    }
    Ok(final_selected)
}

fn push_len_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn push_semver(buf: &mut Vec<u8>, v: SemVer) {
    for part in [v.major, v.minor, v.patch] {
        buf.extend_from_slice(&part.to_le_bytes());
    }
}

/// Computes the content-addressed `GFCAS2-Pkg` lockfile digest over resolved packages,
/// including sorted `deps` and sorted `declared_effects`.
pub fn compute_gfcas2_lock_digest(resolved: &BTreeMap<String, PackageSpec>) -> [u8; 32] {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GFCAS2-PKG-V1\0");
    buf.extend_from_slice(&(resolved.len() as u64).to_le_bytes());
    for (name, pkg) in resolved {
        push_len_str(&mut buf, name);
        push_semver(&mut buf, pkg.version);
        buf.extend_from_slice(&pkg.source_hash);

        let mut sorted_deps = pkg.deps.clone();
        sorted_deps.sort();
        buf.extend_from_slice(&(sorted_deps.len() as u64).to_le_bytes());
        for (dep_name, dep_ver) in &sorted_deps {
            push_len_str(&mut buf, dep_name);
            push_semver(&mut buf, *dep_ver);
        }
        buf.extend_from_slice(&(pkg.declared_effects.len() as u64).to_le_bytes());
        for eff in &pkg.declared_effects {
            push_len_str(&mut buf, eff);
        }
    }
    sha256(&buf)
}

/// `[package]` metadata table inside a `gift.toml` manifest.
#[cfg(feature = "industrial-ops")]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GiftPackageMeta {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_effects: Vec<String>,
}

/// Structured `gift.toml` manifest backed by `toml` and `serde`.
#[cfg(feature = "industrial-ops")]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GiftTomlManifest {
    pub package: GiftPackageMeta,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, String>,
}

/// Parses a `gift.toml` manifest document using `toml::from_str`.
///
/// # Errors
/// Returns a formatted TOML deserialization error if `src` is malformed or missing required fields.
#[cfg(feature = "industrial-ops")]
pub fn parse_gift_toml(src: &str) -> Result<GiftTomlManifest, String> {
    toml::from_str(src).map_err(|e| e.to_string())
}

/// Serializes a `GiftTomlManifest` to pretty-printed TOML using `toml::to_string_pretty`.
///
/// # Errors
/// Returns a formatted TOML serialization error if `m` cannot be represented as valid TOML.
#[cfg(feature = "industrial-ops")]
pub fn serialize_gift_toml(m: &GiftTomlManifest) -> Result<String, String> {
    toml::to_string_pretty(m).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "mvs_pkg_tests.rs"]
mod tests;
