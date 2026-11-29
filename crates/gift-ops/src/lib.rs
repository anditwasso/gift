// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Pure Rust Day-2 operations and control-plane crate.
//!
//! Modules:
//! - [`atomic_publish`]: Atomic filesystem publishing with BLAKE3 manifest signing
//! - [`composition_root_gen`]: Single composition root (`gift.toml`) coherence checking and deterministic `.gift-build` generation
//! - [`worktree_settle`]: Isolated Git worktree execution, dirty-state gating, and atomic merge settlement
//! - [`control_plane_rt`]: `/livez`, `/readyz`, `/metrics`, OTLP spans, and 5-stage graceful drain
//! - [`pitr_gdpr`]: GDPR-safe PITR recovery (mandatory `shred_tombstones` replay + Merkle ledger gate)
//! - [`pkg_resolver`]: Package manager (`gift.lock` v2), PubGrub dependency solver, and zero-RCE build sandbox
//! - [`repro_build_cache`]: Cross-platform bit-reproducible build keys and `BTreeMap`-backed bounded LRU content-addressed cache

pub mod atomic_publish;
pub mod composition_root_gen;
pub mod control_plane_rt;
#[cfg(feature = "sota-wheels")]
pub mod jiff_bridge;
pub mod otlp_openmetrics;
pub mod pitr_gdpr;
pub mod pkg_resolver;
pub mod repro_build_cache;
pub mod workspace_resolver_cache;
pub mod worktree_settle;

use std::path::PathBuf;

/// Unified error type for `gift-ops` (all critical gates use fail-closed semantics).
#[derive(Debug)]
pub enum OpsError {
    Io {
        context: String,
        source: std::io::Error,
    },
    Serde(serde_json::Error),
    InvalidRelativePath(PathBuf),
    ManifestSignatureMismatch {
        manifest_path: PathBuf,
        reason: &'static str,
    },
    ArtifactHashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    DirtyWorktree {
        path: PathBuf,
        porcelain: String,
    },
    GitCommandFailed {
        cmd: String,
        stderr: String,
    },
    PolicyViolation(String),
    DiffHashMismatch {
        expected: String,
        actual: String,
    },
    BaseRefDrifted {
        branch: String,
        expected: String,
        actual: String,
    },
    LedgerVerificationFailed(String),
    InvalidPitrWindow {
        snapshot_ms: u64,
        target_ms: u64,
    },
    GdprResurrectionDetected(Vec<String>),
}

pub type OpsResult<T> = Result<T, OpsError>;
impl std::fmt::Display for OpsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for OpsError {}
impl From<serde_json::Error> for OpsError {
    fn from(e: serde_json::Error) -> Self {
        Self::Serde(e)
    }
}

#[cfg(test)]
pub(crate) struct TestTempDir(std::path::PathBuf);

#[cfg(test)]
impl TestTempDir {
    pub(crate) fn new() -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "gift_ops_test_{}_{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
