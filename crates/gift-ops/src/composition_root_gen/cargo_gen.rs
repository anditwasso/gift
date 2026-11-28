//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::host_bind_gen::render_host_bind_rs;
use super::{
    COMPOSITION_ROOT_DIGEST_DOMAIN, CoherenceError, GiftManifest, HIDDEN_CARGO_TOML_PATH,
    HIDDEN_HOST_BIND_PATH, OpsRuntimeLimits, PortBinding, RequiredPort, SIM_HOST_RUNTIME_CRATE,
    SIM_HOST_RUNTIME_VERSION, TargetProfile, verify_port_coherence,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Deterministic output of [`generate_hidden_cargo_workspace`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedBuildRoot {
    /// Relative path for the generated Cargo manifest (`.gift-build/Cargo.toml`).
    pub cargo_toml_path: String,
    /// Complete `.gift-build/Cargo.toml` contents.
    pub cargo_toml: String,
    /// Relative path for the generated host binding source (`.gift-build/src/host_bind.rs`).
    pub host_bind_path: String,
    /// Complete `.gift-build/src/host_bind.rs` Rust source.
    pub host_bind_rs: String,
    /// Active target profile.
    pub profile: TargetProfile,
    /// Deterministically sorted crate -> version map emitted into `[dependencies]`.
    pub resolved_dependencies: BTreeMap<String, String>,
    /// BLAKE3 hex digest over `(cargo_toml, host_bind_rs)` with domain separation.
    pub content_blake3: String,
}

#[derive(Debug, Clone)]
struct MergedDependency {
    version: String,
    default_features: bool,
    features: BTreeSet<String>,
}

/// Generates the hidden `.gift-build/Cargo.toml` and `.gift-build/src/host_bind.rs`
/// deterministically from `gift.toml` and static effect-row port requirements.
///
/// Fails closed if [`verify_port_coherence`] reports any error.
/// When `manifest.profile == TargetProfile::Dst`, all bound ports are automatically
/// switched to `SimHostAdapter` and host I/O crates are pruned from `[dependencies]`.
pub fn generate_hidden_cargo_workspace(
    manifest: &GiftManifest,
    required_ports: &[RequiredPort],
) -> Result<GeneratedBuildRoot, Vec<CoherenceError>> {
    generate_hidden_cargo_workspace_with_limits(
        manifest,
        required_ports,
        &OpsRuntimeLimits::defaults(),
    )
}

/// Generates `.gift-build/Cargo.toml` and `.gift-build/src/host_bind.rs` using explicit
/// [`OpsRuntimeLimits`] after enforcing the Class 1 K8s graceful shutdown budget invariant.
pub fn generate_hidden_cargo_workspace_with_limits(
    manifest: &GiftManifest,
    required_ports: &[RequiredPort],
    limits: &OpsRuntimeLimits,
) -> Result<GeneratedBuildRoot, Vec<CoherenceError>> {
    if let Err(err) = limits.validate_k8s_grace_budget() {
        return Err(vec![CoherenceError::InvalidManifest {
            field: "limits.ops".to_string(),
            reason: err.to_string(),
        }]);
    }
    verify_port_coherence(manifest, required_ports)?;

    // Build deterministic port -> binding map limited strictly to required_ports (effect pruning).
    let mut bindings_by_port: BTreeMap<&str, &PortBinding> = BTreeMap::new();
    for binding in manifest.bindings.values() {
        bindings_by_port.insert(binding.port_name.as_str(), binding);
    }
    let mut active_bindings: BTreeMap<&str, &PortBinding> = BTreeMap::new();
    for req in required_ports {
        if let Some(&binding) = bindings_by_port.get(req.port_name.as_str()) {
            active_bindings.insert(req.port_name.as_str(), binding);
        }
    }

    // Collect and merge dependencies deterministically.
    let mut merged_deps: BTreeMap<String, MergedDependency> = BTreeMap::new();
    if manifest.profile.is_dst() {
        merged_deps.insert(
            SIM_HOST_RUNTIME_CRATE.to_string(),
            MergedDependency {
                version: SIM_HOST_RUNTIME_VERSION.to_string(),
                default_features: true,
                features: BTreeSet::new(),
            },
        );
    } else {
        for binding in active_bindings.values() {
            if let Some(entry) = merged_deps.get_mut(&binding.adapter_crate) {
                if binding.default_features {
                    entry.default_features = true;
                }
                for feat in &binding.features {
                    if !entry.features.contains(feat.as_str()) {
                        entry.features.insert(feat.clone());
                    }
                }
            } else {
                let mut features = BTreeSet::new();
                for feat in &binding.features {
                    features.insert(feat.clone());
                }
                merged_deps.insert(
                    binding.adapter_crate.clone(),
                    MergedDependency {
                        version: binding.crate_version.clone(),
                        default_features: binding.default_features,
                        features,
                    },
                );
            }
        }
    }

    let cargo_toml = render_cargo_toml(manifest, &merged_deps);
    let host_bind_rs = render_host_bind_rs(manifest, &active_bindings, limits);

    let mut hasher = blake3::Hasher::new();
    hasher.update(COMPOSITION_ROOT_DIGEST_DOMAIN);
    hasher.update(cargo_toml.as_bytes());
    hasher.update(&[0u8]);
    hasher.update(host_bind_rs.as_bytes());
    let content_blake3 = hasher.finalize().to_hex().to_string();

    let resolved_dependencies = merged_deps
        .into_iter()
        .map(|(name, dep)| (name, dep.version))
        .collect();

    Ok(GeneratedBuildRoot {
        cargo_toml_path: HIDDEN_CARGO_TOML_PATH.to_string(),
        cargo_toml,
        host_bind_path: HIDDEN_HOST_BIND_PATH.to_string(),
        host_bind_rs,
        profile: manifest.profile,
        resolved_dependencies,
        content_blake3,
    })
}

pub(super) fn push_sanitized_rust_ident(out: &mut String, raw: &str) {
    let start_len = out.len();
    for (idx, ch) in raw.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        if idx == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        if valid {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.len() == start_len {
        out.push_str("port");
    }
}

pub(super) fn push_endpoint_env_var(out: &mut String, port_name: &str) {
    out.push_str("GIFT_PORT_");
    let start_len = out.len();
    for (idx, ch) in port_name.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        if idx == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        if valid {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push('_');
        }
    }
    if out.len() == start_len {
        out.push_str("PORT");
    }
    out.push_str("_ENDPOINT");
}

fn render_cargo_toml(manifest: &GiftManifest, deps: &BTreeMap<String, MergedDependency>) -> String {
    let mut out = String::with_capacity(512 + deps.len().saturating_mul(96));
    out.push_str("# AUTO-GENERATED BY gift-ops::composition_root_gen (SPEC-M6).\n");
    out.push_str("# Source of truth: gift.toml — DO NOT EDIT MANUALLY.\n\n");
    out.push_str("[package]\n");
    let _ = writeln!(out, "name = \"{}\"", manifest.package_name);
    let _ = writeln!(out, "version = \"{}\"", manifest.version);
    out.push_str("edition = \"2024\"\n");
    out.push_str("publish = false\n\n");

    out.push_str("[lib]\n");
    out.push_str("name = \"");
    push_sanitized_rust_ident(&mut out, &manifest.package_name);
    out.push_str("_host_bind\"\n");
    out.push_str("path = \"src/host_bind.rs\"\n\n");

    out.push_str("[dependencies]\n");
    for (crate_name, dep) in deps {
        if dep.default_features && dep.features.is_empty() {
            let _ = writeln!(out, "{crate_name} = \"{}\"", dep.version);
        } else {
            let _ = write!(out, "{crate_name} = {{ version = \"{}\"", dep.version);
            if !dep.default_features {
                out.push_str(", default-features = false");
            }
            if !dep.features.is_empty() {
                out.push_str(", features = [");
                for (idx, feat) in dep.features.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    let _ = write!(out, "\"{feat}\"");
                }
                out.push(']');
            }
            out.push_str(" }\n");
        }
    }

    out.push('\n');
    match manifest.profile {
        TargetProfile::Server => {
            out.push_str("[profile.release]\n");
            out.push_str("debug = 0\n");
            out.push_str("strip = \"debuginfo\"\n");
            out.push_str("incremental = false\n");
        }
        TargetProfile::Wasm => {
            out.push_str("[profile.release]\n");
            out.push_str("opt-level = \"z\"\n");
            out.push_str("lto = \"fat\"\n");
            out.push_str("codegen-units = 1\n");
            out.push_str("panic = \"abort\"\n");
            out.push_str("strip = \"symbols\"\n");
        }
        TargetProfile::Embedded => {
            out.push_str("[profile.release]\n");
            out.push_str("opt-level = \"z\"\n");
            out.push_str("lto = true\n");
            out.push_str("codegen-units = 1\n");
            out.push_str("panic = \"abort\"\n");
        }
        TargetProfile::Dst => {
            out.push_str("[profile.release]\n");
            out.push_str("debug = 0\n");
            out.push_str("incremental = true\n");
        }
    }

    out
}
