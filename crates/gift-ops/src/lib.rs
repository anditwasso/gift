// @spec(SPEC-M5)
#![forbid(unsafe_code)]


//! Pure Rust Day-2 运维与控制面 crate（替代遗留 TypeScript SEC 控制面）。
//!
//! 模块划分：
//! - [`atomic_publish`]：原子文件系统发布与 BLAKE3 清单签名
//! - [`composition_root_gen`]：单一装配根 `gift.toml` 一致性检查与 `.gift-build` 确定性生成（`SPEC-M6`）
//! - [`worktree_settle`]：Git worktree 隔离执行、脏状态拦截与原子合并结算
//! - [`control_plane_rt`]：`/livez`、`/readyz`、`/metrics`、OTLP Span 与 5 阶段优雅排空
//! - [`pitr_gdpr`]：GDPR 安全 PITR 恢复（`shred_tombstones` 强制重放 + Merkle 账本门禁）
//! - [`pkg_resolver`]：E-08 包管理器 `gift.lock` v2、PubGrub 依赖求解器与零 RCE 构建沙箱
//! - [`repro_build_cache`]：跨平台比特级可复现构建键与基于 `BTreeMap` 的有界 LRU 内容寻址缓存（`SPEC-M6`）


pub mod atomic_publish;
pub mod composition_root_gen;
pub mod control_plane_rt;
pub mod pitr_gdpr;
pub mod pkg_resolver;
pub mod repro_build_cache;
pub mod p1_workspace_resolver_cache;
pub mod worktree_settle;


use std::path::PathBuf;


/// `gift-ops` 统一错误类型（所有关键门禁均采用 fail-closed 语义）。
#[derive(Debug)]
pub enum OpsError {
    Io {
        context: String,
        source: std::io::Error,
    },
    Serde(serde_json::Error),
    InvalidRelativePath(PathBuf),
    ManifestSignatureMismatch { expected: String, actual: String },
    ArtifactHashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    DirtyWorktree { path: PathBuf, porcelain: String },
    GitCommandFailed { cmd: String, stderr: String },
    PolicyViolation(String),
    DiffHashMismatch { expected: String, actual: String },
    BaseRefDrifted {
        branch: String,
        expected: String,
        actual: String,
    },
    LedgerVerificationFailed(String),
    InvalidPitrWindow { snapshot_ms: u64, target_ms: u64 },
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
