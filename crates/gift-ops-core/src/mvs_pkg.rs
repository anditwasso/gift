//! Minimal Version Selection (MVS), `GFCAS2-Pkg` content-addressed lockfile,
//! supply-chain Effect Manifest gate, and offline sysroot manager.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::hash::sha256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSpec {
    pub name: String,
    pub version: SemVer,
    pub source_hash: [u8; 32],
    pub deps: Vec<(String, SemVer)>,
    /// Declared effect capabilities (e.g. `"port Net"`, `"port Fs"`).
    pub declared_effects: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkgError {
    UnauthorizedEffect { pkg: String, effect: String },
    MajorVersionDiamondConflict { pkg: String, v1: SemVer, v2: SemVer },
    MissingPackage(String),
}

/// Two-phase Minimal Version Selection (MVS) with cycle guard:
/// Phase 1 computes max-minimum per `(name, major)`; Phase 2 walks reachable deps,
/// pruning orphans, detecting major-version diamond conflicts, and enforcing `allowed_effects`.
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

/// Compute content-addressed `GFCAS2-Pkg` lockfile digest over resolved packages,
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

/// Parse a `gift.toml` manifest document using `toml::from_str`.
#[cfg(feature = "industrial-ops")]
pub fn parse_gift_toml(src: &str) -> Result<GiftTomlManifest, String> {
    toml::from_str(src).map_err(|e| e.to_string())
}

/// Serialize a `GiftTomlManifest` to pretty-printed TOML using `toml::to_string_pretty`.
#[cfg(feature = "industrial-ops")]
pub fn serialize_gift_toml(m: &GiftTomlManifest) -> Result<String, String> {
    toml::to_string_pretty(m).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn v(major: u32, minor: u32, patch: u32) -> SemVer {
        SemVer::new(major, minor, patch)
    }
    fn pkg(
        name: &str,
        version: SemVer,
        hash: u8,
        deps: &[(&str, SemVer)],
        effs: &[&str],
    ) -> PackageSpec {
        PackageSpec {
            name: name.into(),
            version,
            source_hash: [hash; 32],
            deps: deps.iter().map(|(n, ver)| ((*n).into(), *ver)).collect(),
            declared_effects: effs.iter().map(|e| (*e).into()).collect(),
        }
    }
    fn roots(items: &[(&str, SemVer)]) -> Vec<(String, SemVer)> {
        items.iter().map(|(n, ver)| ((*n).into(), *ver)).collect()
    }

    #[test]
    fn mvs_picks_minimum_satisfying_version_and_blocks_unauthorized_net() {
        let reg = [
            pkg("json", v(1, 1, 0), 1, &[], &[]),
            pkg("json", v(1, 2, 0), 2, &[], &[]),
            pkg("evil", v(1, 0, 0), 9, &[], &["port Net"]),
        ];
        let allowed = BTreeSet::new();
        let res = resolve_mvs(&roots(&[("json", v(1, 1, 0))]), &reg, &allowed).unwrap();
        assert_eq!(res["json"].version, v(1, 1, 0));
        let d1 = compute_gfcas2_lock_digest(&res);
        assert_eq!(d1, compute_gfcas2_lock_digest(&res));
        assert!(matches!(
            resolve_mvs(&roots(&[("evil", v(1, 0, 0))]), &reg, &allowed),
            Err(PkgError::UnauthorizedEffect { .. })
        ));
    }

    #[test]
    fn mvs_two_phase_prunes_orphaned_transitive_deps_from_upgraded_package() {
        let reg = [
            pkg("app_a", v(1, 0, 0), 1, &[("mid", v(1, 0, 0))], &[]),
            pkg("app_b", v(1, 0, 0), 2, &[("mid", v(1, 2, 0))], &[]),
            pkg("mid", v(1, 0, 0), 3, &[("orphan", v(1, 0, 0))], &[]),
            pkg("mid", v(1, 2, 0), 4, &[], &[]),
            pkg("orphan", v(1, 0, 0), 5, &[], &["port Net"]),
        ];
        let res = resolve_mvs(
            &roots(&[("app_a", v(1, 0, 0)), ("app_b", v(1, 0, 0))]),
            &reg,
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(res["mid"].version, v(1, 2, 0));
        assert!(!res.contains_key("orphan"));
        assert_eq!(res.len(), 3);
    }

    #[test]
    fn mvs_handles_dependency_cycles_without_infinite_loop() {
        let reg = [
            pkg("a", v(1, 0, 0), 1, &[("b", v(1, 0, 0))], &[]),
            pkg("b", v(1, 0, 0), 2, &[("a", v(1, 0, 0))], &[]),
        ];
        let res = resolve_mvs(&roots(&[("a", v(1, 0, 0))]), &reg, &BTreeSet::new()).unwrap();
        assert_eq!(
            (res.len(), res["a"].version, res["b"].version),
            (2, v(1, 0, 0), v(1, 0, 0))
        );
    }

    #[test]
    fn mvs_detects_major_version_diamond_conflict() {
        let reg = [
            pkg("p1", v(1, 0, 0), 1, &[("core", v(1, 0, 0))], &[]),
            pkg("p2", v(1, 0, 0), 2, &[("core", v(2, 0, 0))], &[]),
            pkg("core", v(1, 0, 0), 3, &[], &[]),
            pkg("core", v(2, 0, 0), 4, &[], &[]),
        ];
        let err = resolve_mvs(
            &roots(&[("p1", v(1, 0, 0)), ("p2", v(1, 0, 0))]),
            &reg,
            &BTreeSet::new(),
        );
        assert!(matches!(
            err,
            Err(PkgError::MajorVersionDiamondConflict { .. })
        ));
    }

    #[test]
    fn lock_digest_changes_on_dep_or_effect_tampering_and_is_order_independent() {
        let digest = |deps: &[(&str, SemVer)], effs: &[&str]| {
            compute_gfcas2_lock_digest(&BTreeMap::from([(
                "svc".into(),
                pkg("svc", v(1, 0, 0), 7, deps, effs),
            )]))
        };
        let d_base = digest(&[("b", v(1, 0, 0)), ("a", v(1, 1, 0))], &["port Clock"]);
        assert_eq!(
            d_base,
            digest(&[("a", v(1, 1, 0)), ("b", v(1, 0, 0))], &["port Clock"])
        );
        assert_ne!(
            d_base,
            digest(&[("a", v(1, 2, 0)), ("b", v(1, 0, 0))], &["port Clock"])
        );
        assert_ne!(
            d_base,
            digest(
                &[("a", v(1, 1, 0)), ("b", v(1, 0, 0))],
                &["port Clock", "port Net"]
            )
        );
    }

    #[cfg(feature = "industrial-ops")]
    #[test]
    fn gift_toml_manifest_roundtrip_with_package_and_dependencies() {
        let raw = r#"
[package]
name = "ledger-svc"
version = "1.0.0"
edition = "2026"
declared_effects = ["port Clock", "port Db"]

[dependencies]
gift-json = "1.2.0"
gift-std = "1.0.0"
"#;
        let parsed = parse_gift_toml(raw).unwrap();
        assert_eq!(parsed.package.name, "ledger-svc");
        assert_eq!(parsed.package.version, "1.0.0");
        assert_eq!(parsed.package.edition.as_deref(), Some("2026"));
        assert!(
            parsed
                .package
                .declared_effects
                .contains(&String::from("port Clock"))
        );
        assert!(
            parsed
                .package
                .declared_effects
                .contains(&String::from("port Db"))
        );
        assert_eq!(
            parsed.dependencies.get("gift-json").map(String::as_str),
            Some("1.2.0")
        );
        assert_eq!(
            parsed.dependencies.get("gift-std").map(String::as_str),
            Some("1.0.0")
        );

        let serialized = serialize_gift_toml(&parsed).unwrap();
        assert!(serialized.contains("[package]"));
        assert!(serialized.contains("[dependencies]"));

        let reparsed = parse_gift_toml(&serialized).unwrap();
        assert_eq!(reparsed, parsed);
    }

    #[cfg(feature = "industrial-ops")]
    #[test]
    fn gift_toml_manifest_defaults_optional_fields_and_rejects_malformed() {
        let minimal = r#"
[package]
name = "pure-math"
version = "0.1.0"
"#;
        let parsed = parse_gift_toml(minimal).unwrap();
        assert_eq!(parsed.package.name, "pure-math");
        assert_eq!(parsed.package.version, "0.1.0");
        assert!(parsed.package.edition.is_none());
        assert!(parsed.package.declared_effects.is_empty());
        assert!(parsed.dependencies.is_empty());

        let serialized = serialize_gift_toml(&parsed).unwrap();
        assert_eq!(parse_gift_toml(&serialized).unwrap(), parsed);

        assert!(parse_gift_toml("[package\nname = \"broken\"").is_err());
        assert!(parse_gift_toml("[dependencies]\ngift-std = \"1.0.0\"\n").is_err());
    }
}
