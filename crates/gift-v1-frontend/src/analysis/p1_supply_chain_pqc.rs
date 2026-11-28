// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-PQC-01)
#![forbid(unsafe_code)]
//! @spec(SUPPLY-CHAIN-PQC-50DIM)
//!
//! Gift v1.0 Supply-Chain Security, SLSA L3/L4 Provenance & Post-Quantum Crypto Agility
//! (Orthogonal Dimensions #31-#34, +0 Language Keywords).
//!
//! # Minimal Pareto-Optimal Architecture Lock (#31-#34)
//!
//!
//!   **#31 Per-Dependency Static Effect-Budget Sandbox**:
//!   Enforces declarative `gift.toml` per-dependency effect port allowlists
//!   (`DepEffectAllowlist`) statically over the resolved package graph using
//!   sorted `BTreeMap`/`BTreeSet` fixed-point closure. Rejects unauthorized
//!   direct or transitive capabilities with `E-SEC-DEP-EFFECT-EXCEEDED`,
//!   undeclared dependencies with `E-SEC-DEP-UNDECLARED`, and wildcard ambient
//!   authority requests with `E-SEC-DEP-AMBIENT-AUTHORITY`. Zero runtime
//!   sandboxing overhead and +0 language keywords.
//!
//!
//!   **#32 Zero-RCE Build Isolation Policy**:
//!   Eliminates compile-time arbitrary code execution in Zone C by combining
//!   `deny.toml` + `cargo-vet` verification evidence with an offline,
//!   network-isolated, read-only-source sandbox policy (`ZoneCBuildPolicy`).
//!   Unapproved `build.rs` scripts (not SHA-256 pinned) and proc-macros
//!   requesting network, filesystem-write, or environment-secret access are
//!   deterministically rejected by `audit_zero_rce_build_policy`.
//!
//!
//!   **#33 SLSA L3/L4 DSSE Provenance Envelope & CycloneDX SBOM**:
//!   Produces an in-toto Statement v1 / SLSA Provenance v1.0 attestation
//!   (`SlsaProvenanceV1`) wrapped in a DSSE v1.0 envelope (`DsseEnvelope`)
//!   with canonical PAE (`DSSEv1`) encoding for Sigstore Cosign signing.
//!   Binds a deterministic domain-separated SHA-256 Merkle source digest,
//!   a canonical CycloneDX 1.5 JSON SBOM digest, and the Zone C build
//!   isolation policy digest.
//!
//!
//!   **#34 Crypto Agility `AlgId` Envelope & Hybrid PQC**:
//!   Defines a forward-compatible, versioned binary wire envelope
//!   (`CryptoAgileEnvelope`, magic `GFTAGL01`, version 1) parameterized by
//!   immutable `u16` `AlgId` discriminants (`MlKem768X25519`, `MlDsa65Ed25519`,
//!   `Aes256GcmHkdfSha384`, `Blake3Keyed`) aligned with `std/crypto.gift`
//!   domain-separation and 12-byte AEAD nonce invariants. Includes an
//!   explicit lifecycle registry (`AlgPolicyRegistry`) that rejects revoked
//!   or past-sunset algorithms without silent downgrade.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// ============================================================================
// Shared Deterministic Cryptographic & Encoding Helpers
// ============================================================================

/// Domain separator prefix for Merkle source leaf hashes.
pub const MERKLE_LEAF_DOMAIN: &[u8] = b"GIFT-MERKLE-LEAF-V1\0";

/// Domain separator prefix for Merkle source internal node hashes.
pub const MERKLE_NODE_DOMAIN: &[u8] = b"GIFT-MERKLE-NODE-V1\0";

/// Domain separator prefix for empty Merkle source trees.
pub const MERKLE_EMPTY_DOMAIN: &[u8] = b"GIFT-MERKLE-EMPTY-V1\0";

/// Domain separator prefix for `CryptoAgileEnvelope` integrity tags.
pub const CRYPTO_AGILE_TAG_DOMAIN: &[u8] = b"GFTAGL01-INTEGRITY-TAG-V1\0";

/// Diagnostic code for unauthorized dependency effect port usage (#31).
pub const ERR_DEP_EFFECT_EXCEEDED: &str = "E-SEC-DEP-EFFECT-EXCEEDED";

/// Diagnostic code for an observed dependency missing a sandbox allowlist (#31).
pub const ERR_DEP_UNDECLARED: &str = "E-SEC-DEP-UNDECLARED";

/// Diagnostic code for wildcard or ambient authority capability requests (#31).
pub const ERR_DEP_AMBIENT_AUTHORITY: &str = "E-SEC-DEP-AMBIENT-AUTHORITY";

/// Diagnostic code for unapproved or digest-mismatched `build.rs` (#32).
pub const ERR_BUILD_UNAPPROVED_BUILD_RS: &str = "E-SEC-BUILD-UNAPPROVED-BUILD-RS";

/// Diagnostic code for proc-macro sandbox escape attempt (#32).
pub const ERR_BUILD_PROCMACRO_ESCAPE: &str = "E-SEC-BUILD-PROCMACRO-ESCAPE";

/// Diagnostic code for non-offline or network-enabled Zone C build (#32).
pub const ERR_BUILD_NETWORK_ENABLED: &str = "E-SEC-BUILD-NETWORK-ENABLED";

/// Diagnostic code for `deny.toml` policy violation (#32).
pub const ERR_BUILD_DENY_VIOLATION: &str = "E-SEC-BUILD-DENY-VIOLATION";

/// Diagnostic code for missing `cargo-vet` audit certification (#32).
pub const ERR_BUILD_UNVETTED_CRATE: &str = "E-SEC-BUILD-UNVETTED-CRATE";

/// Diagnostic code for writable source tree in Zone C build sandbox (#32).
pub const ERR_BUILD_WRITABLE_SOURCE: &str = "E-SEC-BUILD-WRITABLE-SOURCE";

/// Compute raw 32-byte SHA-256 digest.
fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// Encode bytes as lowercase hexadecimal.
pub fn hex_encode_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Compute lowercase hex SHA-256 digest of a byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode_lower(&sha256_bytes(data))
}

/// Constant-time 32-byte array comparison (aligned with `std.crypto.ConstantTimeEq`).
fn constant_time_eq_32(lhs: &[u8; 32], rhs: &[u8; 32]) -> bool {
    let mut diff: u8 = 0;
    for i in 0..32 {
        diff |= lhs[i] ^ rhs[i];
    }
    diff == 0
}

/// RFC 4648 standard Base64 encoder (padded with `=`).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut idx = 0;
    while idx < input.len() {
        let b0 = input[idx];
        let b1 = if idx + 1 < input.len() {
            input[idx + 1]
        } else {
            0
        };
        let b2 = if idx + 2 < input.len() {
            input[idx + 2]
        } else {
            0
        };
        let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if idx + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if idx + 2 < input.len() {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        idx += 3;
    }
    out
}

/// RFC 4648 standard Base64 decoder (strict padding and alphabet validation).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err("invalid base64 length".to_owned());
    }
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let decode_val = |c: u8| -> Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("invalid base64 character: 0x{c:02x}")),
        }
    };
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let chunks = bytes.len() / 4;
    for chunk_idx in 0..chunks {
        let base = chunk_idx * 4;
        let is_last = chunk_idx + 1 == chunks;
        let c0 = bytes[base];
        let c1 = bytes[base + 1];
        let c2 = bytes[base + 2];
        let c3 = bytes[base + 3];
        if c0 == b'=' || c1 == b'=' {
            return Err("unexpected base64 padding in leading sextets".to_owned());
        }
        let v0 = decode_val(c0)? as u32;
        let v1 = decode_val(c1)? as u32;
        if c2 == b'=' {
            if !is_last || c3 != b'=' {
                return Err("malformed base64 padding".to_owned());
            }
            if (v1 & 0x0f) != 0 {
                return Err("non-zero canonical base64 padding bits".to_owned());
            }
            out.push(((v0 << 2) | (v1 >> 4)) as u8);
        } else if c3 == b'=' {
            if !is_last {
                return Err("malformed base64 padding before final quantum".to_owned());
            }
            let v2 = decode_val(c2)? as u32;
            if (v2 & 0x03) != 0 {
                return Err("non-zero canonical base64 padding bits".to_owned());
            }
            out.push(((v0 << 2) | (v1 >> 4)) as u8);
            out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
        } else {
            let v2 = decode_val(c2)? as u32;
            let v3 = decode_val(c3)? as u32;
            let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

// ============================================================================
// Dimension #31: Per-Dependency Static Effect-Budget Sandbox
// ============================================================================

/// Policy governing how transitive dependency effects are bounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitiveEffectPolicy {
    /// A dependency's effective ports (direct + all transitive dependencies)
    /// must be a subset of its own `allowed_ports`.
    StrictTransitiveCap,
    /// Only direct ports are checked against each package's allowlist, while
    /// every transitive package must itself have an explicit allowlist entry.
    DirectPerNodeOnly,
}

/// Declarative per-dependency effect port allowlist sourced from `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepEffectAllowlist {
    pub package_name: String,
    pub version_req: String,
    pub allowed_ports: BTreeSet<String>,
    pub deny_ambient_authority: bool,
    pub transitive_policy: TransitiveEffectPolicy,
}

/// Workspace-level effect sandbox policy mapping dependency name -> allowlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceEffectSandboxPolicy {
    pub workspace_name: String,
    pub fail_closed_on_undeclared_dep: bool,
    pub allowlists: BTreeMap<String, DepEffectAllowlist>,
}

/// Statically extracted effect summary for a compiled dependency package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepEffectObservation {
    pub package_name: String,
    pub direct_ports: BTreeSet<String>,
    pub dependencies: BTreeSet<String>,
}

/// Structured violation emitted when a dependency breaches its effect budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepEffectViolation {
    pub code: String,
    pub package_name: String,
    pub unauthorized_ports: BTreeSet<String>,
    pub detail: String,
}

/// Successful static effect-budget verification report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectBudgetVerificationReport {
    pub workspace_name: String,
    pub verified_packages: usize,
    pub effective_ports_by_package: BTreeMap<String, BTreeSet<String>>,
    pub report_digest_sha256: String,
}

/// Check whether an effect port name attempts wildcard or ambient authority escalation.
fn is_ambient_or_wildcard_port(port: &str) -> bool {
    port.is_empty()
        || port == "*"
        || port == "ambient"
        || port.ends_with(".*")
        || port.contains('*')
}

/// Compute transitive effect closure over the dependency graph deterministically
/// via fixed-point iteration (cycle-safe, `BTreeMap`/`BTreeSet` only).
fn compute_transitive_effect_closure(
    observations: &BTreeMap<String, DepEffectObservation>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut closure: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (pkg, obs) in observations {
        closure.insert(pkg.clone(), obs.direct_ports.clone());
    }
    let mut changed = true;
    while changed {
        changed = false;
        for (pkg, obs) in observations {
            let mut merged = closure.get(pkg).cloned().unwrap_or_default();
            let before = merged.len();
            for dep in &obs.dependencies {
                if let Some(dep_ports) = closure.get(dep) {
                    for port in dep_ports {
                        merged.insert(port.clone());
                    }
                }
            }
            if merged.len() > before {
                closure.insert(pkg.clone(), merged);
                changed = true;
            }
        }
    }
    closure
}

/// Verify all observed dependency effect ports against `gift.toml` per-dep
/// allowlists (`DepEffectAllowlist`).
///
/// Emits `E-SEC-DEP-EFFECT-EXCEEDED` for any unauthorized direct or transitive
/// effect port, `E-SEC-DEP-UNDECLARED` for unlisted dependencies when
/// `fail_closed_on_undeclared_dep` is true, and `E-SEC-DEP-AMBIENT-AUTHORITY`
/// for wildcard/ambient port requests.
pub fn verify_dependency_effect_budget(
    policy: &WorkspaceEffectSandboxPolicy,
    observations: &BTreeMap<String, DepEffectObservation>,
) -> Result<EffectBudgetVerificationReport, Vec<DepEffectViolation>> {
    let mut violations: Vec<DepEffectViolation> = Vec::new();
    let transitive_closure = compute_transitive_effect_closure(observations);

    for (pkg_name, obs) in observations {
        let Some(allowlist) = policy.allowlists.get(pkg_name) else {
            if policy.fail_closed_on_undeclared_dep {
                violations.push(DepEffectViolation {
                    code: ERR_DEP_UNDECLARED.to_owned(),
                    package_name: pkg_name.clone(),
                    unauthorized_ports: obs.direct_ports.clone(),
                    detail: format!(
                        "dependency `{pkg_name}` is absent from gift.toml [dependencies.*.effects] allowlists"
                    ),
                });
            }
            continue;
        };

        if allowlist.deny_ambient_authority {
            let mut ambient_requested = BTreeSet::new();
            for port in &allowlist.allowed_ports {
                if is_ambient_or_wildcard_port(port) {
                    ambient_requested.insert(port.clone());
                }
            }
            for port in &obs.direct_ports {
                if is_ambient_or_wildcard_port(port) {
                    ambient_requested.insert(port.clone());
                }
            }
            if !ambient_requested.is_empty() {
                violations.push(DepEffectViolation {
                    code: ERR_DEP_AMBIENT_AUTHORITY.to_owned(),
                    package_name: pkg_name.clone(),
                    unauthorized_ports: ambient_requested,
                    detail: format!(
                        "dependency `{pkg_name}` requested wildcard or ambient authority port"
                    ),
                });
            }
        }

        let effective_ports: &BTreeSet<String> = match allowlist.transitive_policy {
            TransitiveEffectPolicy::StrictTransitiveCap => transitive_closure
                .get(pkg_name)
                .unwrap_or(&obs.direct_ports),
            TransitiveEffectPolicy::DirectPerNodeOnly => &obs.direct_ports,
        };

        let exceeded: BTreeSet<String> = effective_ports
            .difference(&allowlist.allowed_ports)
            .cloned()
            .collect();

        if !exceeded.is_empty() {
            let detail = {
                let joined: Vec<&str> = exceeded.iter().map(String::as_str).collect();
                format!(
                    "dependency `{pkg_name}` exceeded gift.toml effect budget with unauthorized ports: [{}]",
                    joined.join(", ")
                )
            };
            violations.push(DepEffectViolation {
                code: ERR_DEP_EFFECT_EXCEEDED.to_owned(),
                package_name: pkg_name.clone(),
                unauthorized_ports: exceeded,
                detail,
            });
        }
    }

    if !violations.is_empty() {
        return Err(violations);
    }

    let canonical_json = serde_json::to_vec(&transitive_closure).unwrap_or_default();
    Ok(EffectBudgetVerificationReport {
        workspace_name: policy.workspace_name.clone(),
        verified_packages: observations.len(),
        effective_ports_by_package: transitive_closure,
        report_digest_sha256: sha256_hex(&canonical_json),
    })
}

/// Minimal parser for `gift.toml` `[dependencies.<pkg>.effects]` allowlist blocks.
///
/// Expected format per block:
/// ```toml
/// [dependencies.http_client.effects]
/// version = "1.2.0"
/// allow = ["net.http", "clock.mono"]
/// deny_ambient_authority = true
/// transitive_policy = "strict"
/// ```
pub fn parse_gift_toml_effect_allowlists(
    toml_src: &str,
) -> Result<BTreeMap<String, DepEffectAllowlist>, String> {
    let mut allowlists: BTreeMap<String, DepEffectAllowlist> = BTreeMap::new();
    let mut current_pkg: Option<String> = None;

    for (line_no, raw_line) in toml_src.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = &line[1..line.len() - 1].trim();
            if let Some(pkg) = header
                .strip_prefix("dependencies.")
                .and_then(|rest| rest.strip_suffix(".effects"))
                .filter(|pkg| !pkg.is_empty())
            {
                let pkg_name = pkg.to_owned();
                allowlists
                    .entry(pkg_name.clone())
                    .or_insert_with(|| DepEffectAllowlist {
                        package_name: pkg_name.clone(),
                        version_req: "*".to_owned(),
                        allowed_ports: BTreeSet::new(),
                        deny_ambient_authority: true,
                        transitive_policy: TransitiveEffectPolicy::StrictTransitiveCap,
                    });
                current_pkg = Some(pkg_name);
            } else {
                current_pkg = None;
            }
            continue;
        }

        let Some(pkg_name) = current_pkg.as_ref() else {
            continue;
        };
        let Some((key_raw, val_raw)) = line.split_once('=') else {
            return Err(format!("line {}: expected key = value", line_no + 1));
        };
        let key = key_raw.trim();
        let val = val_raw.trim();
        let Some(entry) = allowlists.get_mut(pkg_name) else {
            continue;
        };

        match key {
            "version" => {
                entry.version_req = val.trim_matches('"').to_owned();
            }
            "deny_ambient_authority" => {
                entry.deny_ambient_authority = match val {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(format!(
                            "line {}: invalid boolean for deny_ambient_authority",
                            line_no + 1
                        ));
                    }
                };
            }
            "transitive_policy" => {
                entry.transitive_policy = match val.trim_matches('"') {
                    "strict" => TransitiveEffectPolicy::StrictTransitiveCap,
                    "direct" => TransitiveEffectPolicy::DirectPerNodeOnly,
                    other => {
                        return Err(format!(
                            "line {}: unknown transitive_policy `{other}`",
                            line_no + 1
                        ));
                    }
                };
            }
            "allow" => {
                let inner = val
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .ok_or_else(|| format!("line {}: allow must be a TOML array", line_no + 1))?;
                for item in inner.split(',') {
                    let trimmed = item.trim().trim_matches('"').trim();
                    if !trimmed.is_empty() {
                        entry.allowed_ports.insert(trimmed.to_owned());
                    }
                }
            }
            _ => {}
        }
    }

    Ok(allowlists)
}

// ============================================================================
// Dimension #32: Zero-RCE Build Isolation Policy
// ============================================================================

/// Capability bounds granted to an explicitly approved proc-macro crate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcMacroCapability {
    pub crate_name: String,
    pub sha256_pin: String,
    pub allow_network: bool,
    pub allow_fs_write: bool,
    pub allow_env_read: bool,
}

/// Zone C offline sandboxed build isolation policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneCBuildPolicy {
    pub require_offline_mode: bool,
    pub require_network_namespace_isolation: bool,
    pub require_readonly_source_mount: bool,
    pub require_cargo_deny_pass: bool,
    pub require_cargo_vet_certified: bool,
    /// Map of crate name -> approved SHA-256 hex digest of its `build.rs`.
    pub approved_build_scripts: BTreeMap<String, String>,
    /// Map of proc-macro crate name -> explicit capability record.
    pub approved_proc_macros: BTreeMap<String, ProcMacroCapability>,
}

/// Observed build-time metadata for a single crate in the Zone C build graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrateBuildProfile {
    pub crate_name: String,
    pub version: String,
    pub build_rs_sha256: Option<String>,
    pub is_proc_macro: bool,
    pub proc_macro_sha256: Option<String>,
    pub requests_network: bool,
    pub requests_fs_write: bool,
    pub requests_env_read: bool,
    pub cargo_vet_certified: bool,
}

/// Snapshot of the Zone C build environment and supply-chain gate results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildEnvironmentSnapshot {
    pub offline_mode: bool,
    pub network_namespace_isolated: bool,
    pub readonly_source_mount: bool,
    pub deny_toml_present: bool,
    pub cargo_deny_passed: bool,
    pub cargo_deny_advisories: usize,
    pub cargo_deny_banned_crates: usize,
    pub crates: BTreeMap<String, CrateBuildProfile>,
}

/// Individual policy violation detected during Zero-RCE build isolation auditing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildIsolationViolation {
    pub code: String,
    pub subject: String,
    pub detail: String,
}

/// Deterministic audit report for Zero-RCE Zone C build isolation (#32).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildIsolationAudit {
    pub compliant: bool,
    pub audited_crates: usize,
    pub violations: Vec<BuildIsolationViolation>,
    pub policy_digest_sha256: String,
}

/// Audit a Zone C build snapshot against `ZoneCBuildPolicy`.
///
/// Enforces:
///
///   `deny.toml` presence and clean `cargo-deny` check.
///
///   `cargo-vet` certification on every crate in the dependency graph.
///
///   Offline, network-isolated, read-only-source sandbox execution.
///
///   Strict SHA-256 pinning for any `build.rs` script.
///
///   Explicit capability confinement for any proc-macro crate (blocking
///    network, filesystem writes, and unapproved environment reads).
pub fn audit_zero_rce_build_policy(
    policy: &ZoneCBuildPolicy,
    snapshot: &BuildEnvironmentSnapshot,
) -> BuildIsolationAudit {
    let mut violations: Vec<BuildIsolationViolation> = Vec::new();

    if policy.require_offline_mode && !snapshot.offline_mode {
        violations.push(BuildIsolationViolation {
            code: ERR_BUILD_NETWORK_ENABLED.to_owned(),
            subject: "zone-c-builder".to_owned(),
            detail: "Zone C build must execute with --offline --frozen --locked".to_owned(),
        });
    }

    if policy.require_network_namespace_isolation && !snapshot.network_namespace_isolated {
        violations.push(BuildIsolationViolation {
            code: ERR_BUILD_NETWORK_ENABLED.to_owned(),
            subject: "zone-c-sandbox".to_owned(),
            detail: "Zone C build sandbox lacks network namespace isolation".to_owned(),
        });
    }

    if policy.require_readonly_source_mount && !snapshot.readonly_source_mount {
        violations.push(BuildIsolationViolation {
            code: ERR_BUILD_WRITABLE_SOURCE.to_owned(),
            subject: "zone-c-sandbox".to_owned(),
            detail: "Zone C source tree must be mounted read-only during compilation".to_owned(),
        });
    }

    if policy.require_cargo_deny_pass
        && (!snapshot.deny_toml_present
            || !snapshot.cargo_deny_passed
            || snapshot.cargo_deny_advisories > 0
            || snapshot.cargo_deny_banned_crates > 0)
    {
        violations.push(BuildIsolationViolation {
            code: ERR_BUILD_DENY_VIOLATION.to_owned(),
            subject: "deny.toml".to_owned(),
            detail: format!(
                "cargo-deny gate failed (present={}, passed={}, advisories={}, banned={})",
                snapshot.deny_toml_present,
                snapshot.cargo_deny_passed,
                snapshot.cargo_deny_advisories,
                snapshot.cargo_deny_banned_crates
            ),
        });
    }

    for (crate_name, profile) in &snapshot.crates {
        if policy.require_cargo_vet_certified && !profile.cargo_vet_certified {
            violations.push(BuildIsolationViolation {
                code: ERR_BUILD_UNVETTED_CRATE.to_owned(),
                subject: format!("{}@{}", crate_name, profile.version),
                detail: format!("crate `{crate_name}` lacks cargo-vet audit certification"),
            });
        }

        if let Some(actual_build_hash) = &profile.build_rs_sha256 {
            match policy.approved_build_scripts.get(crate_name) {
                None => {
                    violations.push(BuildIsolationViolation {
                        code: ERR_BUILD_UNAPPROVED_BUILD_RS.to_owned(),
                        subject: format!("{}@{}", crate_name, profile.version),
                        detail: format!(
                            "crate `{crate_name}` contains unapproved build.rs (sha256={actual_build_hash})"
                        ),
                    });
                }
                Some(expected_hash) if expected_hash != actual_build_hash => {
                    violations.push(BuildIsolationViolation {
                        code: ERR_BUILD_UNAPPROVED_BUILD_RS.to_owned(),
                        subject: format!("{}@{}", crate_name, profile.version),
                        detail: format!(
                            "crate `{crate_name}` build.rs SHA-256 mismatch (expected={expected_hash}, actual={actual_build_hash})"
                        ),
                    });
                }
                Some(_) => {}
            }
        }

        if profile.is_proc_macro {
            match policy.approved_proc_macros.get(crate_name) {
                None => {
                    violations.push(BuildIsolationViolation {
                        code: ERR_BUILD_PROCMACRO_ESCAPE.to_owned(),
                        subject: format!("{}@{}", crate_name, profile.version),
                        detail: format!("proc-macro crate `{crate_name}` is not in approved list"),
                    });
                }
                Some(cap) => {
                    let hash_ok = profile
                        .proc_macro_sha256
                        .as_deref()
                        .is_some_and(|h| h == cap.sha256_pin);
                    if !hash_ok {
                        violations.push(BuildIsolationViolation {
                            code: ERR_BUILD_PROCMACRO_ESCAPE.to_owned(),
                            subject: format!("{}@{}", crate_name, profile.version),
                            detail: format!("proc-macro `{crate_name}` digest pin mismatch"),
                        });
                    }
                    if profile.requests_network && !cap.allow_network {
                        violations.push(BuildIsolationViolation {
                            code: ERR_BUILD_PROCMACRO_ESCAPE.to_owned(),
                            subject: format!("{}@{}", crate_name, profile.version),
                            detail: format!(
                                "proc-macro `{crate_name}` attempted disallowed network access"
                            ),
                        });
                    }
                    if profile.requests_fs_write && !cap.allow_fs_write {
                        violations.push(BuildIsolationViolation {
                            code: ERR_BUILD_PROCMACRO_ESCAPE.to_owned(),
                            subject: format!("{}@{}", crate_name, profile.version),
                            detail: format!(
                                "proc-macro `{crate_name}` attempted disallowed filesystem write"
                            ),
                        });
                    }
                    if profile.requests_env_read && !cap.allow_env_read {
                        violations.push(BuildIsolationViolation {
                            code: ERR_BUILD_PROCMACRO_ESCAPE.to_owned(),
                            subject: format!("{}@{}", crate_name, profile.version),
                            detail: format!(
                                "proc-macro `{crate_name}` attempted disallowed environment read"
                            ),
                        });
                    }
                }
            }
        }
    }

    let policy_bytes = serde_json::to_vec(policy).unwrap_or_default();
    BuildIsolationAudit {
        compliant: violations.is_empty(),
        audited_crates: snapshot.crates.len(),
        violations,
        policy_digest_sha256: sha256_hex(&policy_bytes),
    }
}

// ============================================================================
// Dimension #33: SLSA L3/L4 DSSE Provenance Envelope & CycloneDX SBOM
// ============================================================================

/// in-toto Statement v1 type URI.
pub const IN_TOTO_STATEMENT_V1_TYPE: &str = "https://in-toto.io/Statement/v1";

/// SLSA Provenance v1.0 predicate type URI.
pub const SLSA_PROVENANCE_V1_PREDICATE_TYPE: &str = "https://slsa.dev/provenance/v1";

/// DSSE payload media type for in-toto statements.
pub const DSSE_IN_TOTO_PAYLOAD_TYPE: &str = "application/vnd.in-toto+json";

/// Achieved SLSA Build Track level derived from build isolation and reproducibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlsaBuildLevel {
    /// Hardened, isolated, ephemeral builder with signed provenance.
    L3,
    /// L3 plus two-party / hermetic bit-for-bit reproducible verification.
    L4,
}

/// Single component entry in a CycloneDX 1.5 SBOM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CycloneDxComponent {
    pub component_type: String,
    pub name: String,
    pub version: String,
    pub purl: String,
    pub sha256: String,
    pub license_spdx: String,
}

/// Canonical CycloneDX 1.5 JSON SBOM payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CycloneDxSbom {
    #[serde(rename = "bomFormat")]
    pub bom_format: String,
    #[serde(rename = "specVersion")]
    pub spec_version: String,
    pub version: u32,
    pub serial_number: String,
    pub components: Vec<CycloneDxComponent>,
}

/// Subject artifact entry inside an in-toto Statement v1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaSubject {
    pub name: String,
    pub digest: BTreeMap<String, String>,
}

/// Resolved dependency descriptor in SLSA Provenance v1.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaResourceDescriptor {
    pub uri: String,
    pub digest: BTreeMap<String, String>,
    pub media_type: String,
}

/// SLSA Provenance v1.0 `buildDefinition` object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaBuildDefinition {
    #[serde(rename = "buildType")]
    pub build_type: String,
    #[serde(rename = "externalParameters")]
    pub external_parameters: BTreeMap<String, String>,
    #[serde(rename = "internalParameters")]
    pub internal_parameters: BTreeMap<String, String>,
    #[serde(rename = "resolvedDependencies")]
    pub resolved_dependencies: Vec<SlsaResourceDescriptor>,
}

/// SLSA Provenance v1.0 `runDetails` object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaRunDetails {
    pub builder_id: String,
    pub invocation_id: String,
    pub started_on_rfc3339: String,
    pub finished_on_rfc3339: String,
    pub hermetic_reproducible: bool,
}

/// SLSA Provenance v1.0 predicate body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaPredicateV1 {
    #[serde(rename = "buildDefinition")]
    pub build_definition: SlsaBuildDefinition,
    #[serde(rename = "runDetails")]
    pub run_details: SlsaRunDetails,
}

/// Complete in-toto Statement v1 carrying a SLSA Provenance v1.0 predicate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaProvenanceV1 {
    #[serde(rename = "_type")]
    pub statement_type: String,
    pub subject: Vec<SlsaSubject>,
    #[serde(rename = "predicateType")]
    pub predicate_type: String,
    pub predicate: SlsaPredicateV1,
}

/// Signature entry inside a DSSE v1.0 envelope (e.g. Sigstore Cosign).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DsseSignature {
    pub keyid: String,
    pub sig: String,
}

/// Dead Simple Signing Envelope (DSSE v1.0) binding payload type, base64 payload, and signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DsseEnvelope {
    #[serde(rename = "payloadType")]
    pub payload_type: String,
    pub payload: String,
    pub signatures: Vec<DsseSignature>,
}

/// Input parameters for emitting a SLSA L3/L4 DSSE provenance bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvenanceEmitRequest {
    pub artifact_name: String,
    pub artifact_sha256: String,
    pub builder_id: String,
    pub invocation_id: String,
    pub started_on_rfc3339: String,
    pub finished_on_rfc3339: String,
    pub source_files: BTreeMap<String, Vec<u8>>,
    pub sbom_components: Vec<CycloneDxComponent>,
    pub build_isolation_policy_sha256: String,
    pub bit_exact_reproducible: bool,
    pub cosign_key_id: Option<String>,
}

/// Complete SLSA Provenance + CycloneDX SBOM + DSSE bundle ready for Cosign signing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceBundle {
    pub slsa_level: SlsaBuildLevel,
    pub merkle_source_sha256: String,
    pub sbom_sha256: String,
    pub pae_sha256: String,
    pub sbom: CycloneDxSbom,
    pub statement: SlsaProvenanceV1,
    pub envelope: DsseEnvelope,
}

/// Errors encountered while verifying a emitted [`ProvenanceBundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvenanceVerifyError {
    InvalidBase64(String),
    InvalidPayloadJson(String),
    StatementMismatch,
    PaeDigestMismatch,
    SbomDigestMismatch,
}

impl fmt::Display for ProvenanceVerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBase64(msg) => write!(f, "invalid DSSE base64 payload: {msg}"),
            Self::InvalidPayloadJson(msg) => write!(f, "invalid DSSE JSON payload: {msg}"),
            Self::StatementMismatch => write!(f, "decoded DSSE payload differs from statement"),
            Self::PaeDigestMismatch => write!(f, "DSSE PAE SHA-256 digest mismatch"),
            Self::SbomDigestMismatch => write!(f, "CycloneDX SBOM SHA-256 digest mismatch"),
        }
    }
}

impl Error for ProvenanceVerifyError {}

/// Compute a deterministic, domain-separated binary Merkle root SHA-256 over
/// `BTreeMap`-ordered source files.
pub fn compute_merkle_source_digest(files: &BTreeMap<String, Vec<u8>>) -> String {
    if files.is_empty() {
        return sha256_hex(MERKLE_EMPTY_DOMAIN);
    }

    let mut level: Vec<[u8; 32]> = Vec::with_capacity(files.len());
    for (path, content) in files {
        let mut hasher = Sha256::new();
        hasher.update(MERKLE_LEAF_DOMAIN);
        hasher.update((path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update((content.len() as u64).to_le_bytes());
        hasher.update(content);
        level.push(hasher.finalize().into());
    }

    while level.len() > 1 {
        let mut next_level = Vec::with_capacity(level.len().div_ceil(2));
        let mut i = 0;
        while i < level.len() {
            let left = level[i];
            let right = if i + 1 < level.len() {
                level[i + 1]
            } else {
                level[i]
            };
            let mut hasher = Sha256::new();
            hasher.update(MERKLE_NODE_DOMAIN);
            hasher.update(left);
            hasher.update(right);
            next_level.push(hasher.finalize().into());
            i += 2;
        }
        level = next_level;
    }

    hex_encode_lower(&level[0])
}

/// Compute canonical DSSE Pre-Authentication Encoding (PAE):
/// `DSSEv1 <len(payloadType)> <payloadType> <len(payload)> <payload>`.
pub fn dsse_pae(payload_type: &str, payload: &[u8]) -> Vec<u8> {
    let header = format!(
        "DSSEv1 {} {} {} ",
        payload_type.len(),
        payload_type,
        payload.len()
    );
    let mut out = Vec::with_capacity(header.len() + payload.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(payload);
    out
}

/// Emit a SLSA L3/L4 DSSE Provenance Envelope + CycloneDX 1.5 SBOM binding the
/// deterministic Merkle source digest and SBOM SHA-256 for Sigstore Cosign signing.
pub fn emit_slsa_dsse_provenance(req: &ProvenanceEmitRequest) -> ProvenanceBundle {
    let merkle_source_sha256 = compute_merkle_source_digest(&req.source_files);

    // Sort SBOM components deterministically by (purl, name, version).
    let mut sorted_components = req.sbom_components.clone();
    sorted_components.sort_by(|a, b| {
        a.purl
            .cmp(&b.purl)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.version.cmp(&b.version))
    });

    let serial_seed = format!(
        "gift-sbom:{}:{}:{}",
        req.artifact_name, req.artifact_sha256, merkle_source_sha256
    );
    let serial_hex = sha256_hex(serial_seed.as_bytes());
    let sbom = CycloneDxSbom {
        bom_format: "CycloneDX".to_owned(),
        spec_version: "1.5".to_owned(),
        version: 1,
        serial_number: format!(
            "urn:uuid:{}-{}-{}-{}-{}",
            &serial_hex[0..8],
            &serial_hex[8..12],
            &serial_hex[12..16],
            &serial_hex[16..20],
            &serial_hex[20..32]
        ),
        components: sorted_components,
    };

    let sbom_bytes = serde_json::to_vec(&sbom).unwrap_or_default();
    let sbom_sha256 = sha256_hex(&sbom_bytes);

    let mut subject_digest = BTreeMap::new();
    subject_digest.insert("sha256".to_owned(), req.artifact_sha256.clone());

    let mut source_digest = BTreeMap::new();
    source_digest.insert("sha256".to_owned(), merkle_source_sha256.clone());

    let mut sbom_digest = BTreeMap::new();
    sbom_digest.insert("sha256".to_owned(), sbom_sha256.clone());

    let mut policy_digest = BTreeMap::new();
    policy_digest.insert(
        "sha256".to_owned(),
        req.build_isolation_policy_sha256.clone(),
    );

    let mut external_parameters = BTreeMap::new();
    external_parameters.insert("artifact".to_owned(), req.artifact_name.clone());
    external_parameters.insert(
        "sourceMerkleSha256".to_owned(),
        merkle_source_sha256.clone(),
    );
    external_parameters.insert("sbomSha256".to_owned(), sbom_sha256.clone());

    let mut internal_parameters = BTreeMap::new();
    internal_parameters.insert(
        "zoneCBuildPolicySha256".to_owned(),
        req.build_isolation_policy_sha256.clone(),
    );
    internal_parameters.insert(
        "bitExactReproducible".to_owned(),
        req.bit_exact_reproducible.to_string(),
    );

    let statement = SlsaProvenanceV1 {
        statement_type: IN_TOTO_STATEMENT_V1_TYPE.to_owned(),
        subject: vec![SlsaSubject {
            name: req.artifact_name.clone(),
            digest: subject_digest,
        }],
        predicate_type: SLSA_PROVENANCE_V1_PREDICATE_TYPE.to_owned(),
        predicate: SlsaPredicateV1 {
            build_definition: SlsaBuildDefinition {
                build_type: "https://gift-lang.org/slsa/build-type/v1".to_owned(),
                external_parameters,
                internal_parameters,
                resolved_dependencies: vec![
                    SlsaResourceDescriptor {
                        uri: "gift+merkle://source-tree".to_owned(),
                        digest: source_digest,
                        media_type: "application/vnd.gift.merkle-tree+sha256".to_owned(),
                    },
                    SlsaResourceDescriptor {
                        uri: format!("gift+sbom://{}", sbom.serial_number),
                        digest: sbom_digest,
                        media_type: "application/vnd.cyclonedx+json".to_owned(),
                    },
                    SlsaResourceDescriptor {
                        uri: "gift+policy://zone-c-build-isolation".to_owned(),
                        digest: policy_digest,
                        media_type: "application/vnd.gift.build-policy+json".to_owned(),
                    },
                ],
            },
            run_details: SlsaRunDetails {
                builder_id: req.builder_id.clone(),
                invocation_id: req.invocation_id.clone(),
                started_on_rfc3339: req.started_on_rfc3339.clone(),
                finished_on_rfc3339: req.finished_on_rfc3339.clone(),
                hermetic_reproducible: req.bit_exact_reproducible,
            },
        },
    };

    let payload_bytes = serde_json::to_vec(&statement).unwrap_or_default();
    let pae = dsse_pae(DSSE_IN_TOTO_PAYLOAD_TYPE, &payload_bytes);
    let pae_sha256 = sha256_hex(&pae);

    let signatures = match &req.cosign_key_id {
        Some(key_id) => vec![DsseSignature {
            keyid: key_id.clone(),
            // Unsigned pre-signing placeholder digest slot; external Cosign KMS/Fulcio
            // replaces this with the detached/OIDC signature over `dsse_pae`.
            sig: base64_encode(&sha256_bytes(&pae)),
        }],
        None => Vec::new(),
    };

    let envelope = DsseEnvelope {
        payload_type: DSSE_IN_TOTO_PAYLOAD_TYPE.to_owned(),
        payload: base64_encode(&payload_bytes),
        signatures,
    };

    let slsa_level = if req.bit_exact_reproducible {
        SlsaBuildLevel::L4
    } else {
        SlsaBuildLevel::L3
    };

    ProvenanceBundle {
        slsa_level,
        merkle_source_sha256,
        sbom_sha256,
        pae_sha256,
        sbom,
        statement,
        envelope,
    }
}

/// Verify internal binding consistency of an emitted [`ProvenanceBundle`].
pub fn verify_dsse_envelope_binding(
    bundle: &ProvenanceBundle,
) -> Result<(), ProvenanceVerifyError> {
    let raw_payload =
        base64_decode(&bundle.envelope.payload).map_err(ProvenanceVerifyError::InvalidBase64)?;
    let decoded_stmt: SlsaProvenanceV1 = serde_json::from_slice(&raw_payload)
        .map_err(|e| ProvenanceVerifyError::InvalidPayloadJson(e.to_string()))?;
    if decoded_stmt != bundle.statement {
        return Err(ProvenanceVerifyError::StatementMismatch);
    }

    let recomputed_pae = dsse_pae(&bundle.envelope.payload_type, &raw_payload);
    if sha256_hex(&recomputed_pae) != bundle.pae_sha256 {
        return Err(ProvenanceVerifyError::PaeDigestMismatch);
    }

    let recomputed_sbom = serde_json::to_vec(&bundle.sbom).unwrap_or_default();
    if sha256_hex(&recomputed_sbom) != bundle.sbom_sha256 {
        return Err(ProvenanceVerifyError::SbomDigestMismatch);
    }

    Ok(())
}

// ============================================================================
// Dimension #34: Crypto Agility `AlgId` Envelope & Hybrid PQC
// ============================================================================

/// Magic header for versioned `CryptoAgileEnvelope` wire frames (`GFTAGL01`).
pub const CRYPTO_AGILE_MAGIC: &[u8; 8] = b"GFTAGL01";

/// Current wire format version for `CryptoAgileEnvelope`.
pub const CRYPTO_AGILE_WIRE_VERSION: u16 = 1;

/// Fixed 12-byte AEAD nonce requirement (aligned with `std/crypto.gift`).
pub const AEAD_NONCE_BYTES: usize = 12;

/// Immutable wire algorithm identifiers for hybrid PQC and classical primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u16)]
pub enum AlgId {
    /// Hybrid Key Encapsulation Mechanism: NIST FIPS 203 ML-KEM-768 + X25519.
    MlKem768X25519 = 0x0101,
    /// Hybrid Digital Signature: NIST FIPS 204 ML-DSA-65 + Ed25519.
    MlDsa65Ed25519 = 0x0201,
    /// Authenticated Encryption with HKDF-SHA-384 key derivation: AES-256-GCM.
    Aes256GcmHkdfSha384 = 0x0301,
    /// Keyed Message Authentication Code / PRF: BLAKE3-256 keyed mode.
    Blake3Keyed = 0x0401,
}

impl AlgId {
    /// Convert to immutable wire `u16` discriminant.
    pub const fn to_wire_u16(self) -> u16 {
        self as u16
    }

    /// Parse from wire `u16` discriminant without silent fallback.
    pub const fn from_wire_u16(raw: u16) -> Option<Self> {
        match raw {
            0x0101 => Some(Self::MlKem768X25519),
            0x0201 => Some(Self::MlDsa65Ed25519),
            0x0301 => Some(Self::Aes256GcmHkdfSha384),
            0x0401 => Some(Self::Blake3Keyed),
            _ => None,
        }
    }

    /// Canonical IANA/NIST-aligned textual identifier.
    pub const fn canonical_name(self) -> &'static str {
        match self {
            Self::MlKem768X25519 => "ML-KEM-768+X25519",
            Self::MlDsa65Ed25519 => "ML-DSA-65+Ed25519",
            Self::Aes256GcmHkdfSha384 => "AES-256-GCM+HKDF-SHA384",
            Self::Blake3Keyed => "BLAKE3-KEYED-256",
        }
    }

    /// True if this algorithm provides hybrid post-quantum resistance.
    pub const fn is_hybrid_pqc(self) -> bool {
        matches!(self, Self::MlKem768X25519 | Self::MlDsa65Ed25519)
    }
}

/// Lifecycle state for an algorithm in the Crypto Agility registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlgLifecycleStatus {
    /// Approved for new generation and verification.
    Active,
    /// Allowed with deprecation warning until `sunset_epoch_secs`, rejected thereafter.
    Deprecated {
        sunset_epoch_secs: u64,
        replacement: AlgId,
    },
    /// Immediately forbidden for both encryption/signing and decryption/verification.
    Revoked { reason: String },
}

/// Deterministic algorithm-deprecation registry (`BTreeMap`-backed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlgPolicyRegistry {
    pub statuses: BTreeMap<AlgId, AlgLifecycleStatus>,
}

impl AlgPolicyRegistry {
    /// Construct the default Gift v1.0 PQC-ready registry with all 4 algorithms active.
    pub fn default_active() -> Self {
        let mut statuses = BTreeMap::new();
        statuses.insert(AlgId::MlKem768X25519, AlgLifecycleStatus::Active);
        statuses.insert(AlgId::MlDsa65Ed25519, AlgLifecycleStatus::Active);
        statuses.insert(AlgId::Aes256GcmHkdfSha384, AlgLifecycleStatus::Active);
        statuses.insert(AlgId::Blake3Keyed, AlgLifecycleStatus::Active);
        Self { statuses }
    }
}

/// Outcome of validating an `AlgId` against an [`AlgPolicyRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlgValidationOutcome {
    /// Algorithm is active with no warnings.
    Allowed,
    /// Algorithm is deprecated but before its sunset timestamp.
    AllowedWithDeprecationWarning {
        sunset_epoch_secs: u64,
        replacement: AlgId,
    },
}

/// Errors produced during `CryptoAgileEnvelope` encoding, decoding, or policy validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoAgilityError {
    BadMagic,
    UnsupportedVersion(u16),
    UnknownAlgId(u16),
    EmptyDomainSeparator,
    InvalidNonceLength {
        expected: usize,
        actual: usize,
    },
    FieldLengthOverflow,
    TruncatedFrame,
    TrailingBytes,
    IntegrityTagMismatch,
    AlgorithmUnregistered(AlgId),
    AlgorithmSunsetExpired {
        alg: AlgId,
        sunset_epoch_secs: u64,
        replacement: AlgId,
    },
    AlgorithmRevoked {
        alg: AlgId,
        reason: String,
    },
}

impl fmt::Display for CryptoAgilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => write!(f, "invalid GFTAGL01 magic header"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported envelope wire version: {v}"),
            Self::UnknownAlgId(id) => write!(f, "unknown AlgId wire discriminant: 0x{id:04x}"),
            Self::EmptyDomainSeparator => write!(f, "domain_separator must not be empty"),
            Self::InvalidNonceLength { expected, actual } => {
                write!(f, "invalid nonce length: expected {expected}, got {actual}")
            }
            Self::FieldLengthOverflow => write!(f, "envelope field exceeds u16/u32 wire limit"),
            Self::TruncatedFrame => write!(f, "truncated CryptoAgileEnvelope frame"),
            Self::TrailingBytes => write!(f, "unexpected trailing bytes in wire frame"),
            Self::IntegrityTagMismatch => write!(f, "envelope integrity tag verification failed"),
            Self::AlgorithmUnregistered(alg) => {
                write!(
                    f,
                    "algorithm {} is not registered in policy",
                    alg.canonical_name()
                )
            }
            Self::AlgorithmSunsetExpired {
                alg,
                sunset_epoch_secs,
                replacement,
            } => write!(
                f,
                "algorithm {} expired at epoch {sunset_epoch_secs}; migrate to {}",
                alg.canonical_name(),
                replacement.canonical_name()
            ),
            Self::AlgorithmRevoked { alg, reason } => {
                write!(f, "algorithm {} is revoked: {reason}", alg.canonical_name())
            }
        }
    }
}

impl Error for CryptoAgilityError {}

/// Validate an algorithm against the deprecation/revocation registry at `now_epoch_secs`.
pub fn validate_algorithm_policy(
    registry: &AlgPolicyRegistry,
    alg_id: AlgId,
    now_epoch_secs: u64,
) -> Result<AlgValidationOutcome, CryptoAgilityError> {
    let status = registry
        .statuses
        .get(&alg_id)
        .ok_or(CryptoAgilityError::AlgorithmUnregistered(alg_id))?;

    match status {
        AlgLifecycleStatus::Active => Ok(AlgValidationOutcome::Allowed),
        AlgLifecycleStatus::Deprecated {
            sunset_epoch_secs,
            replacement,
        } => {
            if now_epoch_secs >= *sunset_epoch_secs {
                Err(CryptoAgilityError::AlgorithmSunsetExpired {
                    alg: alg_id,
                    sunset_epoch_secs: *sunset_epoch_secs,
                    replacement: *replacement,
                })
            } else {
                Ok(AlgValidationOutcome::AllowedWithDeprecationWarning {
                    sunset_epoch_secs: *sunset_epoch_secs,
                    replacement: *replacement,
                })
            }
        }
        AlgLifecycleStatus::Revoked { reason } => Err(CryptoAgilityError::AlgorithmRevoked {
            alg: alg_id,
            reason: reason.clone(),
        }),
    }
}

/// Versioned, self-describing wire envelope supporting hybrid PQC and classical
/// algorithms with explicit domain separation and integrity framing (`GFTAGL01`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CryptoAgileEnvelope {
    pub wire_version: u16,
    pub alg_id: AlgId,
    pub flags: u16,
    pub created_epoch_secs: u64,
    pub key_id: String,
    pub domain_separator: String,
    pub nonce: Vec<u8>,
    pub aad: Vec<u8>,
    pub payload: Vec<u8>,
}

impl CryptoAgileEnvelope {
    /// Validate envelope invariants before encoding or after decoding.
    pub fn validate_invariants(&self) -> Result<(), CryptoAgilityError> {
        if self.wire_version != CRYPTO_AGILE_WIRE_VERSION {
            return Err(CryptoAgilityError::UnsupportedVersion(self.wire_version));
        }
        if self.domain_separator.is_empty() {
            return Err(CryptoAgilityError::EmptyDomainSeparator);
        }
        if self.alg_id == AlgId::Aes256GcmHkdfSha384 && self.nonce.len() != AEAD_NONCE_BYTES {
            return Err(CryptoAgilityError::InvalidNonceLength {
                expected: AEAD_NONCE_BYTES,
                actual: self.nonce.len(),
            });
        }
        Ok(())
    }

    /// Encode this envelope into canonical little-endian `GFTAGL01` binary wire format
    /// with a trailing 32-byte domain-separated SHA-256 frame integrity tag.
    pub fn encode_wire(&self) -> Result<Vec<u8>, CryptoAgilityError> {
        self.validate_invariants()?;

        let key_bytes = self.key_id.as_bytes();
        let dom_bytes = self.domain_separator.as_bytes();
        let key_len =
            u16::try_from(key_bytes.len()).map_err(|_| CryptoAgilityError::FieldLengthOverflow)?;
        let dom_len =
            u16::try_from(dom_bytes.len()).map_err(|_| CryptoAgilityError::FieldLengthOverflow)?;
        let nonce_len =
            u16::try_from(self.nonce.len()).map_err(|_| CryptoAgilityError::FieldLengthOverflow)?;
        let aad_len =
            u32::try_from(self.aad.len()).map_err(|_| CryptoAgilityError::FieldLengthOverflow)?;
        let payload_len = u32::try_from(self.payload.len())
            .map_err(|_| CryptoAgilityError::FieldLengthOverflow)?;

        let total_body = 8
            + 2
            + 2
            + 2
            + 8
            + 2
            + key_bytes.len()
            + 2
            + dom_bytes.len()
            + 2
            + self.nonce.len()
            + 4
            + self.aad.len()
            + 4
            + self.payload.len();
        let mut out = Vec::with_capacity(total_body + 32);

        out.extend_from_slice(CRYPTO_AGILE_MAGIC);
        out.extend_from_slice(&self.wire_version.to_le_bytes());
        out.extend_from_slice(&self.alg_id.to_wire_u16().to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.created_epoch_secs.to_le_bytes());
        out.extend_from_slice(&key_len.to_le_bytes());
        out.extend_from_slice(key_bytes);
        out.extend_from_slice(&dom_len.to_le_bytes());
        out.extend_from_slice(dom_bytes);
        out.extend_from_slice(&nonce_len.to_le_bytes());
        out.extend_from_slice(&self.nonce);
        out.extend_from_slice(&aad_len.to_le_bytes());
        out.extend_from_slice(&self.aad);
        out.extend_from_slice(&payload_len.to_le_bytes());
        out.extend_from_slice(&self.payload);

        let mut hasher = Sha256::new();
        hasher.update(CRYPTO_AGILE_TAG_DOMAIN);
        hasher.update(&out);
        let tag: [u8; 32] = hasher.finalize().into();
        out.extend_from_slice(&tag);

        Ok(out)
    }

    /// Decode and verify a `GFTAGL01` binary wire frame.
    pub const MAX_ENVELOPE_BYTES: usize = 16 * 1024 * 1024;

    pub fn decode_wire(bytes: &[u8]) -> Result<Self, CryptoAgilityError> {
        // Minimum frame: 8 (magic) + 2+2+2+8 (header) + 2+2+2+4+4 (lengths) + 32 (tag) = 68 bytes.
        if bytes.len() > Self::MAX_ENVELOPE_BYTES {
            return Err(CryptoAgilityError::TruncatedFrame);
        }
        if bytes.len() < 68 {
            return Err(CryptoAgilityError::TruncatedFrame);
        }
        let body_len = bytes.len() - 32;
        let body = &bytes[..body_len];
        let trailing_tag: [u8; 32] = bytes[body_len..]
            .try_into()
            .map_err(|_| CryptoAgilityError::TruncatedFrame)?;

        let mut hasher = Sha256::new();
        hasher.update(CRYPTO_AGILE_TAG_DOMAIN);
        hasher.update(body);
        let expected_tag: [u8; 32] = hasher.finalize().into();
        if !constant_time_eq_32(&expected_tag, &trailing_tag) {
            return Err(CryptoAgilityError::IntegrityTagMismatch);
        }

        if &body[0..8] != CRYPTO_AGILE_MAGIC {
            return Err(CryptoAgilityError::BadMagic);
        }

        let mut cursor = 8usize;
        let read_u16 = |buf: &[u8], pos: &mut usize| -> Result<u16, CryptoAgilityError> {
            let end = pos
                .checked_add(2)
                .ok_or(CryptoAgilityError::TruncatedFrame)?;
            if end > buf.len() {
                return Err(CryptoAgilityError::TruncatedFrame);
            }
            let val = u16::from_le_bytes([buf[*pos], buf[*pos + 1]]);
            *pos = end;
            Ok(val)
        };
        let read_u32 = |buf: &[u8], pos: &mut usize| -> Result<u32, CryptoAgilityError> {
            let end = pos
                .checked_add(4)
                .ok_or(CryptoAgilityError::TruncatedFrame)?;
            if end > buf.len() {
                return Err(CryptoAgilityError::TruncatedFrame);
            }
            let val = u32::from_le_bytes([buf[*pos], buf[*pos + 1], buf[*pos + 2], buf[*pos + 3]]);
            *pos = end;
            Ok(val)
        };
        let read_u64 = |buf: &[u8], pos: &mut usize| -> Result<u64, CryptoAgilityError> {
            let end = pos
                .checked_add(8)
                .ok_or(CryptoAgilityError::TruncatedFrame)?;
            if end > buf.len() {
                return Err(CryptoAgilityError::TruncatedFrame);
            }
            let mut arr = [0u8; 8];
            arr.copy_from_slice(&buf[*pos..end]);
            *pos = end;
            Ok(u64::from_le_bytes(arr))
        };
        let read_slice =
            |buf: &[u8], pos: &mut usize, len: usize| -> Result<Vec<u8>, CryptoAgilityError> {
                let end = pos
                    .checked_add(len)
                    .ok_or(CryptoAgilityError::TruncatedFrame)?;
                if end > buf.len() {
                    return Err(CryptoAgilityError::TruncatedFrame);
                }
                let slice = buf[*pos..end].to_vec();
                *pos = end;
                Ok(slice)
            };

        let wire_version = read_u16(body, &mut cursor)?;
        if wire_version != CRYPTO_AGILE_WIRE_VERSION {
            return Err(CryptoAgilityError::UnsupportedVersion(wire_version));
        }

        let alg_raw = read_u16(body, &mut cursor)?;
        let alg_id =
            AlgId::from_wire_u16(alg_raw).ok_or(CryptoAgilityError::UnknownAlgId(alg_raw))?;
        let flags = read_u16(body, &mut cursor)?;
        let created_epoch_secs = read_u64(body, &mut cursor)?;

        let key_len = read_u16(body, &mut cursor)? as usize;
        let key_bytes = read_slice(body, &mut cursor, key_len)?;
        let key_id =
            String::from_utf8(key_bytes).map_err(|_| CryptoAgilityError::TruncatedFrame)?;

        let dom_len = read_u16(body, &mut cursor)? as usize;
        let dom_bytes = read_slice(body, &mut cursor, dom_len)?;
        let domain_separator =
            String::from_utf8(dom_bytes).map_err(|_| CryptoAgilityError::TruncatedFrame)?;

        let nonce_len = read_u16(body, &mut cursor)? as usize;
        let nonce = read_slice(body, &mut cursor, nonce_len)?;

        let aad_len = read_u32(body, &mut cursor)? as usize;
        let aad = read_slice(body, &mut cursor, aad_len)?;

        let payload_len = read_u32(body, &mut cursor)? as usize;
        let payload = read_slice(body, &mut cursor, payload_len)?;

        if cursor != body.len() {
            return Err(CryptoAgilityError::TrailingBytes);
        }

        let env = Self {
            wire_version,
            alg_id,
            flags,
            created_epoch_secs,
            key_id,
            domain_separator,
            nonce,
            aad,
            payload,
        };
        env.validate_invariants()?;
        Ok(env)
    }

    /// Decode a wire frame and immediately validate its `AlgId` against `registry`.
    pub fn decode_and_validate(
        bytes: &[u8],
        registry: &AlgPolicyRegistry,
        now_epoch_secs: u64,
    ) -> Result<(Self, AlgValidationOutcome), CryptoAgilityError> {
        let env = Self::decode_wire(bytes)?;
        let outcome = validate_algorithm_policy(registry, env.alg_id, now_epoch_secs)?;
        Ok((env, outcome))
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn set_of(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn test_dim31_dep_effect_budget_pass_and_transitive_violation() {
        let toml_src = r#"
[dependencies.ledger_core.effects]
version = "1.0.0"
allow = ["clock.mono"]
deny_ambient_authority = true
transitive_policy = "strict"

[dependencies.http_bridge.effects]
version = "0.4.2"
allow = ["net.http", "clock.mono"]
deny_ambient_authority = true
transitive_policy = "strict"
"#;
        let allowlists = parse_gift_toml_effect_allowlists(toml_src).expect("parse gift.toml");
        let policy = WorkspaceEffectSandboxPolicy {
            workspace_name: "acme-ledger".to_owned(),
            fail_closed_on_undeclared_dep: true,
            allowlists,
        };

        let mut ok_obs = BTreeMap::new();
        ok_obs.insert(
            "ledger_core".to_owned(),
            DepEffectObservation {
                package_name: "ledger_core".to_owned(),
                direct_ports: set_of(&["clock.mono"]),
                dependencies: BTreeSet::new(),
            },
        );
        ok_obs.insert(
            "http_bridge".to_owned(),
            DepEffectObservation {
                package_name: "http_bridge".to_owned(),
                direct_ports: set_of(&["net.http"]),
                dependencies: set_of(&["ledger_core"]),
            },
        );

        let report = verify_dependency_effect_budget(&policy, &ok_obs).expect("should pass");
        assert_eq!(report.verified_packages, 2);
        assert_eq!(
            report.effective_ports_by_package.get("http_bridge"),
            Some(&set_of(&["clock.mono", "net.http"]))
        );

        // Now ledger_core transitively depends on http_bridge, exceeding ledger_core's allowlist.
        let mut bad_obs = ok_obs;
        if let Some(ledger) = bad_obs.get_mut("ledger_core") {
            ledger.dependencies.insert("http_bridge".to_owned());
        }
        let violations =
            verify_dependency_effect_budget(&policy, &bad_obs).expect_err("must reject escalation");
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].code, ERR_DEP_EFFECT_EXCEEDED);
        assert_eq!(violations[0].package_name, "ledger_core");
        assert!(violations[0].unauthorized_ports.contains("net.http"));
    }

    #[test]
    fn test_dim32_zero_rce_build_isolation_audit() {
        let mut approved_build_scripts = BTreeMap::new();
        approved_build_scripts.insert("ring-ffi".to_owned(), "aaaa1111".to_owned());

        let mut approved_proc_macros = BTreeMap::new();
        approved_proc_macros.insert(
            "serde_derive".to_owned(),
            ProcMacroCapability {
                crate_name: "serde_derive".to_owned(),
                sha256_pin: "bbbb2222".to_owned(),
                allow_network: false,
                allow_fs_write: false,
                allow_env_read: false,
            },
        );

        let policy = ZoneCBuildPolicy {
            require_offline_mode: true,
            require_network_namespace_isolation: true,
            require_readonly_source_mount: true,
            require_cargo_deny_pass: true,
            require_cargo_vet_certified: true,
            approved_build_scripts,
            approved_proc_macros,
        };

        let mut clean_crates = BTreeMap::new();
        clean_crates.insert(
            "serde_derive".to_owned(),
            CrateBuildProfile {
                crate_name: "serde_derive".to_owned(),
                version: "1.0.210".to_owned(),
                build_rs_sha256: None,
                is_proc_macro: true,
                proc_macro_sha256: Some("bbbb2222".to_owned()),
                requests_network: false,
                requests_fs_write: false,
                requests_env_read: false,
                cargo_vet_certified: true,
            },
        );

        let clean_snapshot = BuildEnvironmentSnapshot {
            offline_mode: true,
            network_namespace_isolated: true,
            readonly_source_mount: true,
            deny_toml_present: true,
            cargo_deny_passed: true,
            cargo_deny_advisories: 0,
            cargo_deny_banned_crates: 0,
            crates: clean_crates,
        };
        let clean_audit = audit_zero_rce_build_policy(&policy, &clean_snapshot);
        assert!(clean_audit.compliant);
        assert!(clean_audit.violations.is_empty());

        // Inject unapproved build.rs + proc-macro network escape + unvetted crate.
        let mut hostile_snapshot = clean_snapshot;
        hostile_snapshot.crates.insert(
            "evil_macro".to_owned(),
            CrateBuildProfile {
                crate_name: "evil_macro".to_owned(),
                version: "0.1.0".to_owned(),
                build_rs_sha256: Some("deadbeef".to_owned()),
                is_proc_macro: true,
                proc_macro_sha256: Some("cafebabe".to_owned()),
                requests_network: true,
                requests_fs_write: true,
                requests_env_read: false,
                cargo_vet_certified: false,
            },
        );
        let hostile_audit = audit_zero_rce_build_policy(&policy, &hostile_snapshot);
        assert!(!hostile_audit.compliant);
        let codes: BTreeSet<&str> = hostile_audit
            .violations
            .iter()
            .map(|v| v.code.as_str())
            .collect();
        assert!(codes.contains(ERR_BUILD_UNVETTED_CRATE));
        assert!(codes.contains(ERR_BUILD_UNAPPROVED_BUILD_RS));
        assert!(codes.contains(ERR_BUILD_PROCMACRO_ESCAPE));
    }

    #[test]
    fn test_dim33_slsa_l4_dsse_provenance_and_sbom_binding() {
        let mut source_files = BTreeMap::new();
        source_files.insert(
            "src/main.gift".to_owned(),
            b"fn main() -> Int { 42 }".to_vec(),
        );
        source_files.insert(
            "gift.toml".to_owned(),
            b"[package]\nname = \"demo\"\n".to_vec(),
        );

        let req = ProvenanceEmitRequest {
            artifact_name: "demo-linux-x86_64".to_owned(),
            artifact_sha256: sha256_hex(b"elf-binary-bytes"),
            builder_id: "https://github.com/gift-lang/hermetic-builder@v1".to_owned(),
            invocation_id: "run-2026-11-27-001".to_owned(),
            started_on_rfc3339: "2026-11-27T00:00:00Z".to_owned(),
            finished_on_rfc3339: "2026-11-27T00:01:12Z".to_owned(),
            source_files,
            sbom_components: vec![CycloneDxComponent {
                component_type: "library".to_owned(),
                name: "std.crypto".to_owned(),
                version: "1.0.0".to_owned(),
                purl: "pkg:gift/std.crypto@1.0.0".to_owned(),
                sha256: sha256_hex(b"std-crypto-ir"),
                license_spdx: "MPL-2.0".to_owned(),
            }],
            build_isolation_policy_sha256: sha256_hex(b"zone-c-policy"),
            bit_exact_reproducible: true,
            cosign_key_id: Some("sigstore://fulcio.sigstore.dev".to_owned()),
        };

        let bundle = emit_slsa_dsse_provenance(&req);
        assert_eq!(bundle.slsa_level, SlsaBuildLevel::L4);
        assert_eq!(bundle.envelope.payload_type, DSSE_IN_TOTO_PAYLOAD_TYPE);
        assert_eq!(bundle.statement.statement_type, IN_TOTO_STATEMENT_V1_TYPE);
        assert_eq!(
            bundle.statement.predicate_type,
            SLSA_PROVENANCE_V1_PREDICATE_TYPE
        );
        assert_eq!(bundle.sbom.bom_format, "CycloneDX");
        verify_dsse_envelope_binding(&bundle).expect("DSSE binding must verify");
    }

    #[test]
    fn test_dim34_crypto_agile_envelope_roundtrip_and_deprecation() {
        let env = CryptoAgileEnvelope {
            wire_version: CRYPTO_AGILE_WIRE_VERSION,
            alg_id: AlgId::MlKem768X25519,
            flags: 0x0001,
            created_epoch_secs: 1_795_737_600,
            key_id: "kms://prod/pqc-kem-2026".to_owned(),
            domain_separator: "gift.pqc.session.v1".to_owned(),
            nonce: vec![0x11; 12],
            aad: b"tenant:acme".to_vec(),
            payload: vec![0xaa, 0xbb, 0xcc, 0xdd],
        };

        let wire = env.encode_wire().expect("encode GFTAGL01");
        let registry = AlgPolicyRegistry::default_active();
        let (decoded, outcome) =
            CryptoAgileEnvelope::decode_and_validate(&wire, &registry, 1_795_737_700)
                .expect("decode and validate");
        assert_eq!(decoded, env);
        assert_eq!(outcome, AlgValidationOutcome::Allowed);
        assert!(decoded.alg_id.is_hybrid_pqc());

        // Tampering any byte must fail integrity tag verification.
        let mut tampered = wire;
        let last_payload_idx = tampered.len() - 33;
        tampered[last_payload_idx] ^= 0x01;
        assert_eq!(
            CryptoAgileEnvelope::decode_wire(&tampered),
            Err(CryptoAgilityError::IntegrityTagMismatch)
        );

        // Deprecation & sunset enforcement.
        let mut retiring_registry = AlgPolicyRegistry::default_active();
        retiring_registry.statuses.insert(
            AlgId::Blake3Keyed,
            AlgLifecycleStatus::Deprecated {
                sunset_epoch_secs: 1_800_000_000,
                replacement: AlgId::Aes256GcmHkdfSha384,
            },
        );
        assert_eq!(
            validate_algorithm_policy(&retiring_registry, AlgId::Blake3Keyed, 1_799_999_999),
            Ok(AlgValidationOutcome::AllowedWithDeprecationWarning {
                sunset_epoch_secs: 1_800_000_000,
                replacement: AlgId::Aes256GcmHkdfSha384,
            })
        );
        assert_eq!(
            validate_algorithm_policy(&retiring_registry, AlgId::Blake3Keyed, 1_800_000_000),
            Err(CryptoAgilityError::AlgorithmSunsetExpired {
                alg: AlgId::Blake3Keyed,
                sunset_epoch_secs: 1_800_000_000,
                replacement: AlgId::Aes256GcmHkdfSha384,
            })
        );
    }
}
