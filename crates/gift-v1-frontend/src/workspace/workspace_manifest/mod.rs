//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gift v1.0 multi-file workspace manifest (`gift.toml`), dependency DAG resolution,
//! and offline lockfile (`gift.lock`) verification.
//!
//! Pure `std` implementation with deterministic `BTreeMap`/`BTreeSet` ordering and
//! FIPS 180-4 SHA-256 content digests.

mod graph;
mod limits;
mod lockfile;
#[cfg(test)]
mod tests;
mod toml_parser;
mod toml_values;

use std::collections::BTreeMap;
use std::fmt;

pub use graph::WorkspaceGraph;
pub use limits::{
    CodecLimits, CompilerLimits, CoreM0Limits, LimitsConfig, LspLimits, ObserveLimits, OpsLimits,
    ResilienceLimits, RuntimeLimits, Rust0ArchitectureLimits, Rust0MechanizationLimits, SmtLimits,
    TargetLimits, VmLimits, WireLimits,
};
pub use lockfile::{GiftLockfile, compute_deterministic_digest, generate_lockfile};
pub use toml_parser::parse_gift_toml;

/// Error code for malformed `gift.toml` or `gift.lock` syntax and schema violations.
pub const ERR_PKG_PARSE: &str = "E-PKG-PARSE";
/// Error code for cyclic package dependencies in a workspace DAG.
pub const ERR_PKG_CYCLE: &str = "E-PKG-CYCLE";
/// Error code for missing workspace members or unresolved local path dependencies.
pub const ERR_PKG_MISSING_MEMBER: &str = "E-PKG-MISSING-MEMBER";
/// Error code for lockfile digest, file-set, or root-hash drift.
pub const ERR_PKG_LOCK_DRIFT: &str = "E-PKG-LOCK-DRIFT";
/// Error code for Class 1 cross-table limit law violations in `gift.toml [limits.*]`.
pub const ERR_LIMIT_CLASS1_VIOLATION: &str = "E-LIMIT-CLASS1-VIOLATION";
/// Error code for Class 1 target-derived stack law violations (`effective_step_stack_bytes <= thread_stack_bytes / 4`).
pub const ERR_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";

/// Structured diagnostic error for manifest parsing, DAG resolution, and lockfile checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub code: &'static str,
    pub line: Option<usize>,
    pub message: String,
}

impl ManifestError {
    pub fn parse(line: usize, message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_PARSE,
            line: Some(line),
            message: message.into(),
        }
    }

    pub fn parse_global(message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_PARSE,
            line: None,
            message: message.into(),
        }
    }

    pub fn cycle(cycle_nodes: &[String]) -> Self {
        Self {
            code: ERR_PKG_CYCLE,
            line: None,
            message: format!("cyclic dependency detected: {}", cycle_nodes.join(" -> ")),
        }
    }

    pub fn missing_member(member: impl AsRef<str>, detail: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_MISSING_MEMBER,
            line: None,
            message: format!(
                "missing workspace member '{}': {}",
                member.as_ref(),
                detail.into()
            ),
        }
    }

    pub fn lock_drift(message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_LOCK_DRIFT,
            line: None,
            message: message.into(),
        }
    }

    pub fn limit_class1_violation(message: impl Into<String>) -> Self {
        Self {
            code: ERR_LIMIT_CLASS1_VIOLATION,
            line: None,
            message: message.into(),
        }
    }

    pub fn limit_stack_law(message: impl Into<String>) -> Self {
        Self {
            code: ERR_LIMIT_STACK_LAW,
            line: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "[{}] line {}: {}", self.code, line, self.message),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Package metadata from the `[package]` section of `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMeta {
    pub name: String,
    pub version: String,
    pub edition: String,
    pub entry: Option<String>,
    pub description: Option<String>,
}

/// Workspace configuration from the `[workspace]` section of `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceConfig {
    pub members: Vec<String>,
    pub exclude: Vec<String>,
    pub resolver: Option<String>,
}

/// Single dependency specification from `[dependencies]` or `[dependencies.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencySpec {
    pub name: String,
    pub version: Option<String>,
    pub path: Option<String>,
    pub optional: bool,
    pub features: Vec<String>,
}

/// Parsed representation of a Gift v1.0 `gift.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GiftManifest {
    pub package: Option<PackageMeta>,
    pub workspace: Option<WorkspaceConfig>,
    pub dependencies: BTreeMap<String, DependencySpec>,
    pub limits: LimitsConfig,
    /// Target profiles explicitly declared in this manifest. `limits.targets`
    /// also contains built-in default policies, so build-target selection must
    /// use this set instead of inferring intent from the merged defaults.
    pub declared_target_profiles: std::collections::BTreeSet<String>,
}
