// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

use super::{
    CapabilityZone, PackageRegistry, PkgError, ResolvedGraph, SemVer, BUDGET_DIGEST_DOMAIN,
    ERR_LOCK_BUDGET_DRIFT, ERR_LOCK_DRIFT, GFI1_DIGEST_DOMAIN, GIFT_LOCK_V2_VERSION,
    LOCK_DIGEST_DOMAIN, TREE_DIGEST_DOMAIN,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

// ============================================================================
// 3. `GiftLockV2`: deterministic canonical `gift.lock` v2 serialization, deserialization, and digest lock verification.
// ============================================================================

/// Computes a hex-encoded BLAKE3 digest with a domain-separation prefix.
pub fn compute_domain_blake3(domain: &[u8], payload: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(payload);
    hasher.finalize().to_hex().to_string()
}

/// Computes a deterministic POSIX-canonical BLAKE3 digest over a source tree aggregated in lexicographical path order.
pub fn compute_source_tree_blake3(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(TREE_DIGEST_DOMAIN);
    for (path, bytes) in files {
        hasher.update(&(path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finalize().to_hex().to_string()
}

/// Computes a deterministic BLAKE3 digest over a package capability zone and permitted effect set.
pub fn compute_effect_budget_blake3(
    zone: CapabilityZone,
    allowed_effects: &BTreeSet<String>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BUDGET_DIGEST_DOMAIN);
    hasher.update(zone.as_str().as_bytes());
    hasher.update(b"\0");
    for eff in allowed_effects {
        hasher.update(&(eff.len() as u64).to_le_bytes());
        hasher.update(eff.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

pub(super) fn is_valid_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Locked package entry containing the BLAKE3 digest triple (source tree, interface, and capability budget).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedPackage {
    pub name: String,
    pub version: SemVer,
    pub namespace_id: String,
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
    pub dependencies: BTreeMap<String, String>,
}

impl LockedPackage {
    pub fn canonical_key(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }
}

/// Live package digest snapshot used to detect lockfile drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageDigestSnapshot {
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
}

/// Deterministic canonical `gift.lock` v2 lockfile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftLockV2 {
    pub version: u32,
    pub sysroot_blake3: String,
    pub packages: BTreeMap<String, LockedPackage>,
    pub lockfile_blake3: String,
}

impl GiftLockV2 {
    /// Builds a `gift.lock` v2 lockfile in canonical lexicographical order and computes its overall integrity digest.
    pub fn new(sysroot_blake3: impl Into<String>, packages: Vec<LockedPackage>) -> Self {
        let mut map = BTreeMap::new();
        for pkg in packages {
            map.insert(pkg.canonical_key(), pkg);
        }
        let mut lock = Self {
            version: GIFT_LOCK_V2_VERSION,
            sysroot_blake3: sysroot_blake3.into(),
            packages: map,
            lockfile_blake3: String::new(),
        };
        lock.lockfile_blake3 = lock.compute_lockfile_blake3();
        lock
    }

    /// Constructs a `gift.lock` v2 lockfile directly from a resolved graph and package registry.
    pub fn from_resolved_graph(
        sysroot_blake3: impl Into<String>,
        graph: &ResolvedGraph,
        registry: &PackageRegistry,
    ) -> Self {
        let mut locked = Vec::with_capacity(graph.nodes.len());
        for node in graph.nodes.values() {
            let (src_hash, gfi1_hash, budget_hash) =
                match registry.get_manifest(&node.name, &node.version) {
                    Some(m) => (
                        m.source_tree_blake3.clone(),
                        m.gfi1_iface_blake3.clone(),
                        m.effect_budget_blake3.clone(),
                    ),
                    None => {
                        let seed = format!("{}@{}", node.name, node.version);
                        (
                            compute_domain_blake3(TREE_DIGEST_DOMAIN, seed.as_bytes()),
                            compute_domain_blake3(GFI1_DIGEST_DOMAIN, seed.as_bytes()),
                            compute_domain_blake3(BUDGET_DIGEST_DOMAIN, seed.as_bytes()),
                        )
                    }
                };
            let dependencies = node
                .resolved_deps
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect();
            locked.push(LockedPackage {
                name: node.name.clone(),
                version: node.version.clone(),
                namespace_id: node.namespace_id.clone(),
                source_tree_blake3: src_hash,
                gfi1_iface_blake3: gfi1_hash,
                effect_budget_blake3: budget_hash,
                dependencies,
            });
        }
        Self::new(sysroot_blake3, locked)
    }

    /// Computes the domain-separated BLAKE3 integrity digest over the canonical payload (excluding `lockfile_blake3` itself).
    pub fn compute_lockfile_blake3(&self) -> String {
        let body = self.canonical_body();
        compute_domain_blake3(LOCK_DIGEST_DOMAIN, body.as_bytes())
    }

    fn write_locked_packages(&self, out: &mut String) {
        for pkg in self.packages.values() {
            out.push_str("\n[[package]]\nname = \"");
            write_escaped_lock_str(out, &pkg.name);
            let _ = write!(out, "\"\nversion = \"{}\"\nnamespace_id = \"", pkg.version);
            write_escaped_lock_str(out, &pkg.namespace_id);
            out.push_str("\"\nsource_tree_blake3 = \"");
            write_escaped_lock_str(out, &pkg.source_tree_blake3);
            out.push_str("\"\ngfi1_iface_blake3 = \"");
            write_escaped_lock_str(out, &pkg.gfi1_iface_blake3);
            out.push_str("\"\neffect_budget_blake3 = \"");
            write_escaped_lock_str(out, &pkg.effect_budget_blake3);
            out.push_str("\"\ndependencies = [");
            for (idx, (k, v)) in pkg.dependencies.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push('"');
                write_escaped_lock_str(out, k);
                out.push('=');
                write_escaped_lock_str(out, v);
                out.push('"');
            }
            out.push_str("]\n");
        }
    }

    fn canonical_body(&self) -> String {
        let mut out = String::with_capacity(192 + self.packages.len().saturating_mul(384));
        let _ = writeln!(out, "version = {}", self.version);
        out.push_str("sysroot_blake3 = \"");
        write_escaped_lock_str(&mut out, &self.sysroot_blake3);
        out.push_str("\"\n");
        self.write_locked_packages(&mut out);
        out
    }

    /// Serializes into deterministic canonical `gift.lock` v2 text.
    pub fn to_canonical_string(&self) -> String {
        let mut out = String::with_capacity(320 + self.packages.len().saturating_mul(384));
        out.push_str("# gift.lock v2 - canonical deterministic lockfile\n");
        let _ = writeln!(out, "version = {}", self.version);
        out.push_str("sysroot_blake3 = \"");
        write_escaped_lock_str(&mut out, &self.sysroot_blake3);
        out.push_str("\"\nlockfile_blake3 = \"");
        write_escaped_lock_str(&mut out, &self.lockfile_blake3);
        out.push_str("\"\n");
        self.write_locked_packages(&mut out);
        out
    }

    /// Strictly deserializes `gift.lock` v2 and validates its protocol version and integrity digest.
    pub fn from_canonical_str(input: &str) -> Result<Self, PkgError> {
        let mut version: Option<u32> = None;
        let mut sysroot_blake3: Option<String> = None;
        let mut lockfile_blake3: Option<String> = None;
        let mut packages: BTreeMap<String, LockedPackage> = BTreeMap::new();

        let mut in_package = false;
        let mut cur_name: Option<String> = None;
        let mut cur_version: Option<SemVer> = None;
        let mut cur_ns: Option<String> = None;
        let mut cur_src: Option<String> = None;
        let mut cur_gfi1: Option<String> = None;
        let mut cur_budget: Option<String> = None;
        let mut cur_deps: Option<BTreeMap<String, String>> = None;

        let flush_package = |line_no: usize,
                             packages: &mut BTreeMap<String, LockedPackage>,
                             cur_name: &mut Option<String>,
                             cur_version: &mut Option<SemVer>,
                             cur_ns: &mut Option<String>,
                             cur_src: &mut Option<String>,
                             cur_gfi1: &mut Option<String>,
                             cur_budget: &mut Option<String>,
                             cur_deps: &mut Option<BTreeMap<String, String>>|
         -> Result<(), PkgError> {
            let name = cur_name.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `name` in [[package]]".to_string(),
            })?;
            let ver = cur_version.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `version` in [[package]]".to_string(),
            })?;
            let namespace_id = cur_ns.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `namespace_id` in [[package]]".to_string(),
            })?;
            let source_tree_blake3 = cur_src.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `source_tree_blake3` in [[package]]".to_string(),
            })?;
            let gfi1_iface_blake3 = cur_gfi1.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `gfi1_iface_blake3` in [[package]]".to_string(),
            })?;
            let effect_budget_blake3 = cur_budget.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `effect_budget_blake3` in [[package]]".to_string(),
            })?;
            let dependencies = cur_deps.take().unwrap_or_default();

            let pkg = LockedPackage {
                name,
                version: ver,
                namespace_id,
                source_tree_blake3,
                gfi1_iface_blake3,
                effect_budget_blake3,
                dependencies,
            };
            let key = pkg.canonical_key();
            if packages.insert(key.clone(), pkg).is_some() {
                return Err(PkgError::LockfileParseError {
                    line: line_no,
                    reason: format!("duplicate locked package `{key}`"),
                });
            }
            Ok(())
        };

        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "[[package]]" {
                if in_package {
                    flush_package(
                        line_no,
                        &mut packages,
                        &mut cur_name,
                        &mut cur_version,
                        &mut cur_ns,
                        &mut cur_src,
                        &mut cur_gfi1,
                        &mut cur_budget,
                        &mut cur_deps,
                    )?;
                }
                in_package = true;
                continue;
            }

            let (key, val) = line.split_once('=').ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: format!("expected `key = value`, got `{line}`"),
            })?;
            let key = key.trim();
            let val = val.trim();

            if !in_package {
                match key {
                    "version" => {
                        let parsed =
                            val.parse::<u32>()
                                .map_err(|_| PkgError::LockfileParseError {
                                    line: line_no,
                                    reason: format!("invalid integer version `{val}`"),
                                })?;
                        version = Some(parsed);
                    }
                    "sysroot_blake3" => {
                        sysroot_blake3 = Some(parse_quoted_str(val, line_no)?);
                    }
                    "lockfile_blake3" => {
                        lockfile_blake3 = Some(parse_quoted_str(val, line_no)?);
                    }
                    other => {
                        return Err(PkgError::LockfileParseError {
                            line: line_no,
                            reason: format!("unknown top-level key `{other}`"),
                        });
                    }
                }
            } else {
                match key {
                    "name" => cur_name = Some(parse_quoted_str(val, line_no)?),
                    "version" => {
                        let s = parse_quoted_str(val, line_no)?;
                        cur_version = Some(SemVer::parse(&s)?);
                    }
                    "namespace_id" => cur_ns = Some(parse_quoted_str(val, line_no)?),
                    "source_tree_blake3" => cur_src = Some(parse_quoted_str(val, line_no)?),
                    "gfi1_iface_blake3" => cur_gfi1 = Some(parse_quoted_str(val, line_no)?),
                    "effect_budget_blake3" => cur_budget = Some(parse_quoted_str(val, line_no)?),
                    "dependencies" => {
                        cur_deps = Some(parse_deps_array(val, line_no)?);
                    }
                    other => {
                        return Err(PkgError::LockfileParseError {
                            line: line_no,
                            reason: format!("unknown package key `{other}`"),
                        });
                    }
                }
            }
        }

        if in_package {
            flush_package(
                input.lines().count(),
                &mut packages,
                &mut cur_name,
                &mut cur_version,
                &mut cur_ns,
                &mut cur_src,
                &mut cur_gfi1,
                &mut cur_budget,
                &mut cur_deps,
            )?;
        }

        let version = version.ok_or(PkgError::LockfileParseError {
            line: 1,
            reason: "missing `version` header".to_string(),
        })?;
        if version != GIFT_LOCK_V2_VERSION {
            return Err(PkgError::LockfileVersionUnsupported {
                expected: GIFT_LOCK_V2_VERSION,
                actual: version,
            });
        }
        let sysroot_blake3 = sysroot_blake3.ok_or(PkgError::LockfileParseError {
            line: 1,
            reason: "missing `sysroot_blake3` header".to_string(),
        })?;
        let lockfile_blake3 = lockfile_blake3.ok_or(PkgError::LockfileParseError {
            line: 1,
            reason: "missing `lockfile_blake3` header".to_string(),
        })?;

        let lock = Self {
            version,
            sysroot_blake3,
            packages,
            lockfile_blake3,
        };
        lock.verify_integrity()?;
        Ok(lock)
    }

    /// Verifies lockfile protocol version, digest formatting, and overall `lockfile_blake3` integrity.
    pub fn verify_integrity(&self) -> Result<(), PkgError> {
        if self.version != GIFT_LOCK_V2_VERSION {
            return Err(PkgError::LockfileVersionUnsupported {
                expected: GIFT_LOCK_V2_VERSION,
                actual: self.version,
            });
        }
        if !is_valid_blake3_hex(&self.sysroot_blake3) {
            return Err(PkgError::LockfileDigestDrift {
                code: ERR_LOCK_DRIFT.to_string(),
                package: "<sysroot>".to_string(),
                field: "sysroot_blake3".to_string(),
                expected: "64 lowercase hex chars".to_string(),
                actual: self.sysroot_blake3.clone(),
            });
        }
        for (key, pkg) in &self.packages {
            if !is_valid_blake3_hex(&pkg.source_tree_blake3) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "source_tree_blake3".to_string(),
                    expected: "64 lowercase hex chars".to_string(),
                    actual: pkg.source_tree_blake3.clone(),
                });
            }
            if !is_valid_blake3_hex(&pkg.gfi1_iface_blake3) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "gfi1_iface_blake3".to_string(),
                    expected: "64 lowercase hex chars".to_string(),
                    actual: pkg.gfi1_iface_blake3.clone(),
                });
            }
            if !is_valid_blake3_hex(&pkg.effect_budget_blake3) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_BUDGET_DRIFT.to_string(),
                    package: key.clone(),
                    field: "effect_budget_blake3".to_string(),
                    expected: "64 lowercase hex chars".to_string(),
                    actual: pkg.effect_budget_blake3.clone(),
                });
            }
        }

        let recomputed = self.compute_lockfile_blake3();
        if recomputed != self.lockfile_blake3 {
            return Err(PkgError::LockfileIntegrityMismatch {
                code: ERR_LOCK_DRIFT.to_string(),
                expected: self.lockfile_blake3.clone(),
                actual: recomputed,
            });
        }
        Ok(())
    }

    /// Verifies that live digest triples for all workspace packages exactly match `gift.lock` v2 (fail-closed).
    pub fn verify_package_digests(
        &self,
        actual_snapshots: &BTreeMap<String, PackageDigestSnapshot>,
    ) -> Result<(), PkgError> {
        self.verify_integrity()?;

        for (key, locked) in &self.packages {
            let actual =
                actual_snapshots
                    .get(key)
                    .ok_or_else(|| PkgError::LockfileDigestDrift {
                        code: ERR_LOCK_DRIFT.to_string(),
                        package: key.clone(),
                        field: "presence".to_string(),
                        expected: "present".to_string(),
                        actual: "missing".to_string(),
                    })?;

            if actual.source_tree_blake3 != locked.source_tree_blake3 {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "source_tree_blake3".to_string(),
                    expected: locked.source_tree_blake3.clone(),
                    actual: actual.source_tree_blake3.clone(),
                });
            }
            if actual.gfi1_iface_blake3 != locked.gfi1_iface_blake3 {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "gfi1_iface_blake3".to_string(),
                    expected: locked.gfi1_iface_blake3.clone(),
                    actual: actual.gfi1_iface_blake3.clone(),
                });
            }
            if actual.effect_budget_blake3 != locked.effect_budget_blake3 {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_BUDGET_DRIFT.to_string(),
                    package: key.clone(),
                    field: "effect_budget_blake3".to_string(),
                    expected: locked.effect_budget_blake3.clone(),
                    actual: actual.effect_budget_blake3.clone(),
                });
            }
        }

        for extra_key in actual_snapshots.keys() {
            if !self.packages.contains_key(extra_key) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: extra_key.clone(),
                    field: "presence".to_string(),
                    expected: "absent".to_string(),
                    actual: "unexpected package".to_string(),
                });
            }
        }

        Ok(())
    }
}

fn write_escaped_lock_str(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
}

fn parse_quoted_str(raw: &str, line: usize) -> Result<String, PkgError> {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| PkgError::LockfileParseError {
            line,
            reason: format!("expected quoted string, got `{raw}`"),
        })?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    return Err(PkgError::LockfileParseError {
                        line,
                        reason: format!("unsupported escape `\\{other}`"),
                    });
                }
                None => {
                    return Err(PkgError::LockfileParseError {
                        line,
                        reason: "trailing backslash in string".to_string(),
                    });
                }
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_deps_array(raw: &str, line: usize) -> Result<BTreeMap<String, String>, PkgError> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| PkgError::LockfileParseError {
            line,
            reason: format!("expected array `[...]`, got `{raw}`"),
        })?
        .trim();
    let mut deps = BTreeMap::new();
    if inner.is_empty() {
        return Ok(deps);
    }
    for item in inner.split(',') {
        let entry = parse_quoted_str(item.trim(), line)?;
        let (k, v) = entry.split_once('=').ok_or(PkgError::LockfileParseError {
            line,
            reason: format!("invalid dependency entry `{entry}`, expected `name=version`"),
        })?;
        deps.insert(k.to_string(), v.to_string());
    }
    Ok(deps)
}

