//! Production capability-gated real OS I/O host adapter (`OsIoHost`).
//!
//! Enforces fail-closed capability bitmask gating (`OsCapabilities`), strict
//! canonical path-traversal and symlink-escape sandboxing under `sandbox_root`,
//! loopback-only bounded TCP I/O, monotonic/wall clock queries, and a bounded
//! structured `AuditEntry` ring buffer recording every allowed and denied call.

use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::std_registry::{CapFlag, CapabilityGate};
use crate::vm::VmError;

/// Default maximum TCP request or response payload size (1 MiB).
pub const DEFAULT_MAX_TCP_PAYLOAD_BYTES: usize = 1024 * 1024;
/// Default maximum sandboxed file read or write size (16 MiB).
pub const DEFAULT_MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
/// Default TCP connect timeout.
pub const DEFAULT_TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Default TCP read/write timeout.
pub const DEFAULT_TCP_IO_TIMEOUT: Duration = Duration::from_secs(5);
/// Default bounded capacity of the structured audit ring buffer.
pub const DEFAULT_MAX_AUDIT_ENTRIES: usize = 4096;

/// Bitmask flag for loopback TCP network access.
pub const CAP_BIT_NET_LOOPBACK: u8 = 1 << 0;
/// Bitmask flag for sandboxed filesystem reads.
pub const CAP_BIT_FS_READ: u8 = 1 << 1;
/// Bitmask flag for sandboxed atomic filesystem writes.
pub const CAP_BIT_FS_WRITE: u8 = 1 << 2;
/// Bitmask flag for monotonic clock queries.
pub const CAP_BIT_CLOCK_MONOTONIC: u8 = 1 << 3;
/// Bitmask flag for wall clock queries.
pub const CAP_BIT_CLOCK_WALL: u8 = 1 << 4;

static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Explicit fail-closed OS capability bitmask for [`OsIoHost`].
///
/// [`Default::default`] denies every capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OsCapabilities {
    /// Permit binding, connecting, and exchanging payloads on loopback TCP only.
    pub net_loopback: bool,
    /// Permit reading files strictly within `sandbox_root`.
    pub fs_read: bool,
    /// Permit atomic file writes strictly within `sandbox_root`.
    pub fs_write: bool,
    /// Permit querying the OS monotonic clock (`Instant`).
    pub clock_monotonic: bool,
    /// Permit querying the OS wall clock (`SystemTime`).
    pub clock_wall: bool,
}

impl OsCapabilities {
    /// Returns a fail-closed capability set with all capabilities denied.
    #[must_use]
    pub const fn deny_all() -> Self {
        Self {
            net_loopback: false,
            fs_read: false,
            fs_write: false,
            clock_monotonic: false,
            clock_wall: false,
        }
    }

    /// Returns a capability set with all OS host capabilities granted.
    #[must_use]
    pub const fn allow_all() -> Self {
        Self {
            net_loopback: true,
            fs_read: true,
            fs_write: true,
            clock_monotonic: true,
            clock_wall: true,
        }
    }

    /// Decodes a 5-bit capability bitmask into [`OsCapabilities`].
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            net_loopback: (bits & CAP_BIT_NET_LOOPBACK) != 0,
            fs_read: (bits & CAP_BIT_FS_READ) != 0,
            fs_write: (bits & CAP_BIT_FS_WRITE) != 0,
            clock_monotonic: (bits & CAP_BIT_CLOCK_MONOTONIC) != 0,
            clock_wall: (bits & CAP_BIT_CLOCK_WALL) != 0,
        }
    }

    /// Encodes [`OsCapabilities`] into its canonical 5-bit bitmask.
    #[must_use]
    pub const fn to_bits(self) -> u8 {
        let mut bits = 0u8;
        if self.net_loopback {
            bits |= CAP_BIT_NET_LOOPBACK;
        }
        if self.fs_read {
            bits |= CAP_BIT_FS_READ;
        }
        if self.fs_write {
            bits |= CAP_BIT_FS_WRITE;
        }
        if self.clock_monotonic {
            bits |= CAP_BIT_CLOCK_MONOTONIC;
        }
        if self.clock_wall {
            bits |= CAP_BIT_CLOCK_WALL;
        }
        bits
    }

    /// Derives [`OsCapabilities`] from `gift-runtime`'s [`CapabilityGate`].
    #[must_use]
    pub fn from_capability_gate(gate: &CapabilityGate) -> Self {
        let allow_net = gate.check_module_access("std.net").is_ok();
        let allow_fs = gate.check_module_access("std.fs").is_ok();
        let allow_clock = gate.check_module_access("std.time").is_ok();
        Self {
            net_loopback: allow_net,
            fs_read: allow_fs,
            fs_write: allow_fs,
            clock_monotonic: allow_clock,
            clock_wall: allow_clock,
        }
    }

    /// Converts granted [`OsCapabilities`] into a matching [`CapabilityGate`].
    #[must_use]
    pub fn to_capability_gate(self) -> CapabilityGate {
        let mut gate = CapabilityGate::deny_all();
        if self.net_loopback {
            gate.grant(CapFlag::AllowNet);
        }
        if self.fs_read || self.fs_write {
            gate.grant(CapFlag::AllowFs);
        }
        if self.clock_monotonic || self.clock_wall {
            gate.grant(CapFlag::AllowClock);
        }
        gate
    }

    /// Builder enabling or disabling loopback TCP access.
    #[must_use]
    pub const fn with_net_loopback(mut self, enabled: bool) -> Self {
        self.net_loopback = enabled;
        self
    }

    /// Builder enabling or disabling sandboxed filesystem reads.
    #[must_use]
    pub const fn with_fs_read(mut self, enabled: bool) -> Self {
        self.fs_read = enabled;
        self
    }

    /// Builder enabling or disabling sandboxed atomic filesystem writes.
    #[must_use]
    pub const fn with_fs_write(mut self, enabled: bool) -> Self {
        self.fs_write = enabled;
        self
    }

    /// Builder enabling or disabling monotonic clock queries.
    #[must_use]
    pub const fn with_clock_monotonic(mut self, enabled: bool) -> Self {
        self.clock_monotonic = enabled;
        self
    }

    /// Builder enabling or disabling wall clock queries.
    #[must_use]
    pub const fn with_clock_wall(mut self, enabled: bool) -> Self {
        self.clock_wall = enabled;
        self
    }
}

/// Specific host effect kind recorded in [`AuditEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsEffectKind {
    NetBindLoopback,
    NetConnectLoopback,
    NetExchange,
    FsReadFile,
    FsWriteFileAtomic,
    ClockMonotonic,
    ClockWall,
}

/// Audit verdict recorded for every host effect invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditDecision {
    Allowed,
    Denied,
}

/// Structured audit record for an allowed or denied OS host effect call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    /// Monotonically increasing sequence number across the host's lifetime.
    pub seq: u64,
    /// Monotonic elapsed nanoseconds since [`OsIoHost`] creation.
    pub elapsed_nanos: u128,
    /// Host effect invoked.
    pub effect: OsEffectKind,
    /// Whether the effect was permitted or denied.
    pub decision: AuditDecision,
    /// Normalized target descriptor (path, loopback socket address, or clock name).
    pub target: String,
    /// Payload bytes transferred (0 for denials or clock queries).
    pub bytes: usize,
    /// Optional denial or failure reason.
    pub reason: Option<String>,
}

/// Resource and timeout ceilings enforced by [`OsIoHost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsIoLimits {
    /// Maximum TCP request or response payload size in bytes.
    pub max_tcp_payload_bytes: usize,
    /// Maximum sandboxed file read or write size in bytes.
    pub max_file_bytes: usize,
    /// Timeout for establishing loopback TCP connections.
    pub tcp_connect_timeout: Duration,
    /// Timeout for TCP socket reads.
    pub tcp_read_timeout: Duration,
    /// Timeout for TCP socket writes.
    pub tcp_write_timeout: Duration,
    /// Maximum entries retained in the audit ring buffer.
    pub max_audit_entries: usize,
}

impl Default for OsIoLimits {
    fn default() -> Self {
        Self {
            max_tcp_payload_bytes: DEFAULT_MAX_TCP_PAYLOAD_BYTES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            tcp_connect_timeout: DEFAULT_TCP_CONNECT_TIMEOUT,
            tcp_read_timeout: DEFAULT_TCP_IO_TIMEOUT,
            tcp_write_timeout: DEFAULT_TCP_IO_TIMEOUT,
            max_audit_entries: DEFAULT_MAX_AUDIT_ENTRIES,
        }
    }
}

/// Error returned by [`OsIoHost`] operations.
#[derive(Debug)]
pub enum OsIoError {
    /// Required capability bit was not granted (fail-closed).
    CapabilityDenied(&'static str),
    /// Requested filesystem path escaped or attempted to traverse outside `sandbox_root`.
    PathTraversal(String),
    /// Requested TCP address was not a loopback IP (`127.0.0.0/8` or `::1`).
    NonLoopbackAddress(SocketAddr),
    /// Request, response, or file exceeded configured byte cap.
    PayloadTooLarge { limit: usize, actual: usize },
    /// Underlying OS I/O error.
    Io(io::Error),
}

impl OsIoError {
    /// Converts a capability denial into [`VmError::CapabilityDenied`], or maps
    /// other host errors into a deterministic runtime trap.
    #[must_use]
    pub fn to_vm_error(&self) -> VmError {
        match self {
            Self::CapabilityDenied(cap) => {
                VmError::CapabilityDenied(format!("os host capability denied: {cap}"))
            }
            Self::PathTraversal(msg) => {
                VmError::CapabilityDenied(format!("sandbox path traversal denied: {msg}"))
            }
            Self::NonLoopbackAddress(addr) => {
                VmError::CapabilityDenied(format!("non-loopback TCP address denied: {addr}"))
            }
            Self::PayloadTooLarge { .. } | Self::Io(_) => VmError::Trap(1),
        }
    }
}

impl fmt::Display for OsIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapabilityDenied(cap) => write!(f, "capability denied: `{cap}`"),
            Self::PathTraversal(detail) => write!(f, "path traversal rejected: {detail}"),
            Self::NonLoopbackAddress(addr) => {
                write!(f, "non-loopback TCP address rejected: {addr}")
            }
            Self::PayloadTooLarge { limit, actual } => {
                write!(f, "payload size {actual} exceeds cap of {limit} bytes")
            }
            Self::Io(err) => write!(f, "OS I/O error: {err}"),
        }
    }
}

impl std::error::Error for OsIoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for OsIoError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Capability-gated production OS I/O host adapter.
#[derive(Debug)]
pub struct OsIoHost {
    capabilities: OsCapabilities,
    sandbox_root: PathBuf,
    limits: OsIoLimits,
    boot_instant: Instant,
    audit_log: VecDeque<AuditEntry>,
    audit_seq: u64,
    audit_dropped: u64,
}

impl OsIoHost {
    /// Creates a new [`OsIoHost`] scoped to `sandbox_root` with all capabilities denied.
    #[must_use]
    pub fn new(sandbox_root: impl Into<PathBuf>) -> Self {
        Self {
            capabilities: OsCapabilities::deny_all(),
            sandbox_root: sandbox_root.into(),
            limits: OsIoLimits::default(),
            boot_instant: Instant::now(),
            audit_log: VecDeque::new(),
            audit_seq: 0,
            audit_dropped: 0,
        }
    }

    /// Configures explicit [`OsCapabilities`].
    #[must_use]
    pub const fn with_capabilities(mut self, capabilities: OsCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Configures [`OsCapabilities`] derived from `gift-runtime`'s [`CapabilityGate`].
    #[must_use]
    pub fn with_capability_gate(mut self, gate: &CapabilityGate) -> Self {
        self.capabilities = OsCapabilities::from_capability_gate(gate);
        self
    }

    /// Configures custom timeout, payload, and audit ring buffer limits.
    #[must_use]
    pub const fn with_limits(mut self, limits: OsIoLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Returns the active capability bitmask.
    #[must_use]
    pub const fn capabilities(&self) -> OsCapabilities {
        self.capabilities
    }

    /// Returns the configured filesystem sandbox root.
    #[must_use]
    pub fn sandbox_root(&self) -> &Path {
        &self.sandbox_root
    }

    /// Returns the configured I/O limits.
    #[must_use]
    pub const fn limits(&self) -> OsIoLimits {
        self.limits
    }

    /// Returns a read-only view of the bounded audit ring buffer.
    #[must_use]
    pub const fn audit_log(&self) -> &VecDeque<AuditEntry> {
        &self.audit_log
    }

    /// Returns the number of oldest audit records evicted due to ring buffer capacity.
    #[must_use]
    pub const fn audit_dropped_count(&self) -> u64 {
        self.audit_dropped
    }

    /// Clears all buffered audit records while preserving the monotonic sequence counter.
    pub fn clear_audit_log(&mut self) {
        self.audit_log.clear();
    }

    fn record_audit(
        &mut self,
        effect: OsEffectKind,
        decision: AuditDecision,
        target: impl Into<String>,
        bytes: usize,
        reason: Option<String>,
    ) {
        self.audit_seq = self.audit_seq.saturating_add(1);
        let entry = AuditEntry {
            seq: self.audit_seq,
            elapsed_nanos: self.boot_instant.elapsed().as_nanos(),
            effect,
            decision,
            target: target.into(),
            bytes,
            reason,
        };
        if self.limits.max_audit_entries == 0 {
            self.audit_dropped = self.audit_dropped.saturating_add(1);
            return;
        }
        while self.audit_log.len() >= self.limits.max_audit_entries {
            self.audit_log.pop_front();
            self.audit_dropped = self.audit_dropped.saturating_add(1);
        }
        self.audit_log.push_back(entry);
    }

    /// Reads a file strictly inside `sandbox_root`.
    ///
    /// Rejects missing `fs_read` capability, `..` traversal, absolute paths,
    /// symlinks escaping `sandbox_root`, and files exceeding `max_file_bytes`.
    pub fn fs_read_file(&mut self, rel_path: impl AsRef<Path>) -> Result<Vec<u8>, OsIoError> {
        let rel = rel_path.as_ref();
        let target_label = rel.display().to_string();
        if !self.capabilities.fs_read {
            self.record_audit(
                OsEffectKind::FsReadFile,
                AuditDecision::Denied,
                target_label,
                0,
                Some(String::from("fs_read capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("fs_read"));
        }

        let clean_rel = match sanitize_relative_path(rel) {
            Ok(p) => p,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsReadFile,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(err);
            }
        };

        let canon_root = match canonical_sandbox_root(&self.sandbox_root) {
            Ok(root) => root,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsReadFile,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(err);
            }
        };

        let candidate = canon_root.join(&clean_rel);
        let canon_target = match fs::canonicalize(&candidate) {
            Ok(path) => path,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsReadFile,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(OsIoError::Io(err));
            }
        };

        if !canon_target.starts_with(&canon_root) {
            let err = OsIoError::PathTraversal(format!(
                "canonical path `{}` escapes sandbox root",
                rel.display()
            ));
            self.record_audit(
                OsEffectKind::FsReadFile,
                AuditDecision::Denied,
                target_label,
                0,
                Some(err.to_string()),
            );
            return Err(err);
        }

        let file = match fs::File::open(&canon_target) {
            Ok(f) => f,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsReadFile,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(OsIoError::Io(err));
            }
        };

        let limit = self.limits.max_file_bytes;
        let mut buf = Vec::new();
        let read_res = file.take((limit as u64).saturating_add(1)).read_to_end(&mut buf);
        if let Err(err) = read_res {
            self.record_audit(
                OsEffectKind::FsReadFile,
                AuditDecision::Denied,
                target_label,
                0,
                Some(err.to_string()),
            );
            return Err(OsIoError::Io(err));
        }

        if buf.len() > limit {
            let err = OsIoError::PayloadTooLarge { limit, actual: buf.len() };
            self.record_audit(
                OsEffectKind::FsReadFile,
                AuditDecision::Denied,
                target_label,
                buf.len(),
                Some(err.to_string()),
            );
            return Err(err);
        }

        self.record_audit(
            OsEffectKind::FsReadFile,
            AuditDecision::Allowed,
            target_label,
            buf.len(),
            None,
        );
        Ok(buf)
    }

    /// Atomically writes `data` to `rel_path` strictly inside `sandbox_root`.
    ///
    /// Writes to a unique temporary sibling file in the canonical parent directory,
    /// calls `sync_all`, and atomically renames it into place. Rejects missing
    /// `fs_write` capability, `..` traversal, absolute paths, symlink escapes,
    /// symlink targets, and payloads exceeding `max_file_bytes`.
    pub fn fs_write_file_atomic(
        &mut self,
        rel_path: impl AsRef<Path>,
        data: &[u8],
    ) -> Result<usize, OsIoError> {
        let rel = rel_path.as_ref();
        let target_label = rel.display().to_string();
        if !self.capabilities.fs_write {
            self.record_audit(
                OsEffectKind::FsWriteFileAtomic,
                AuditDecision::Denied,
                target_label,
                0,
                Some(String::from("fs_write capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("fs_write"));
        }

        if data.len() > self.limits.max_file_bytes {
            let err = OsIoError::PayloadTooLarge {
                limit: self.limits.max_file_bytes,
                actual: data.len(),
            };
            self.record_audit(
                OsEffectKind::FsWriteFileAtomic,
                AuditDecision::Denied,
                target_label,
                data.len(),
                Some(err.to_string()),
            );
            return Err(err);
        }

        let clean_rel = match sanitize_relative_path(rel) {
            Ok(p) => p,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsWriteFileAtomic,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(err);
            }
        };

        let Some(file_name) = clean_rel.file_name().map(std::ffi::OsStr::to_os_string) else {
            let err = OsIoError::PathTraversal(String::from("target path has no file name"));
            self.record_audit(
                OsEffectKind::FsWriteFileAtomic,
                AuditDecision::Denied,
                target_label,
                0,
                Some(err.to_string()),
            );
            return Err(err);
        };

        let canon_root = match canonical_sandbox_root(&self.sandbox_root) {
            Ok(root) => root,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsWriteFileAtomic,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(err);
            }
        };

        // Walk and verify every ancestor directory component before creating missing ones.
        let mut cur_dir = canon_root.clone();
        if let Some(parent_rel) = clean_rel.parent() {
            for comp in parent_rel.components() {
                if let Component::Normal(seg) = comp {
                    cur_dir.push(seg);
                    match fs::symlink_metadata(&cur_dir) {
                        Ok(meta) => {
                            if meta.file_type().is_symlink() {
                                let resolved = fs::canonicalize(&cur_dir).map_err(|_| {
                                    OsIoError::PathTraversal(format!(
                                        "dangling symlink ancestor in `{}`",
                                        rel.display()
                                    ))
                                });
                                match resolved {
                                    Ok(p) if p.starts_with(&canon_root) => {
                                        cur_dir = p;
                                    }
                                    Ok(_) | Err(_) => {
                                        let err = OsIoError::PathTraversal(format!(
                                            "symlink ancestor escapes sandbox root in `{}`",
                                            rel.display()
                                        ));
                                        self.record_audit(
                                            OsEffectKind::FsWriteFileAtomic,
                                            AuditDecision::Denied,
                                            target_label,
                                            0,
                                            Some(err.to_string()),
                                        );
                                        return Err(err);
                                    }
                                }
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {
                            if let Err(err) = fs::create_dir(&cur_dir) {
                                self.record_audit(
                                    OsEffectKind::FsWriteFileAtomic,
                                    AuditDecision::Denied,
                                    target_label,
                                    0,
                                    Some(err.to_string()),
                                );
                                return Err(OsIoError::Io(err));
                            }
                        }
                        Err(err) => {
                            self.record_audit(
                                OsEffectKind::FsWriteFileAtomic,
                                AuditDecision::Denied,
                                target_label,
                                0,
                                Some(err.to_string()),
                            );
                            return Err(OsIoError::Io(err));
                        }
                    }
                }
            }
        }

        let canon_parent = match fs::canonicalize(&cur_dir) {
            Ok(p) => p,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::FsWriteFileAtomic,
                    AuditDecision::Denied,
                    target_label,
                    0,
                    Some(err.to_string()),
                );
                return Err(OsIoError::Io(err));
            }
        };

        if !canon_parent.starts_with(&canon_root) {
            let err = OsIoError::PathTraversal(format!(
                "canonical parent escapes sandbox root for `{}`",
                rel.display()
            ));
            self.record_audit(
                OsEffectKind::FsWriteFileAtomic,
                AuditDecision::Denied,
                target_label,
                0,
                Some(err.to_string()),
            );
            return Err(err);
        }

        let final_path = canon_parent.join(&file_name);
        if let Ok(meta) = fs::symlink_metadata(&final_path)
            && meta.file_type().is_symlink()
        {
            let err = OsIoError::PathTraversal(format!(
                "refusing atomic write over symlink target `{}`",
                rel.display()
            ));
            self.record_audit(
                OsEffectKind::FsWriteFileAtomic,
                AuditDecision::Denied,
                target_label,
                0,
                Some(err.to_string()),
            );
            return Err(err);
        }

        let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!(".gift_tmp_{}_{}", std::process::id(), seq);
        let tmp_path = canon_parent.join(tmp_name);

        let write_result = (|| -> io::Result<()> {
            let mut tmp_file =
                OpenOptions::new().write(true).create_new(true).open(&tmp_path)?;
            tmp_file.write_all(data)?;
            tmp_file.sync_all()?;
            drop(tmp_file);
            fs::rename(&tmp_path, &final_path)?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            self.record_audit(
                OsEffectKind::FsWriteFileAtomic,
                AuditDecision::Denied,
                target_label,
                0,
                Some(err.to_string()),
            );
            return Err(OsIoError::Io(err));
        }

        self.record_audit(
            OsEffectKind::FsWriteFileAtomic,
            AuditDecision::Allowed,
            target_label,
            data.len(),
            None,
        );
        Ok(data.len())
    }

    /// Binds a real TCP listener strictly on `127.0.0.1:<port>`.
    pub fn tcp_bind_loopback(&mut self, port: u16) -> Result<TcpListener, OsIoError> {
        let req_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        if !self.capabilities.net_loopback {
            self.record_audit(
                OsEffectKind::NetBindLoopback,
                AuditDecision::Denied,
                req_addr.to_string(),
                0,
                Some(String::from("net_loopback capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("net_loopback"));
        }

        match TcpListener::bind(req_addr) {
            Ok(listener) => {
                let bound_label = listener
                    .local_addr()
                    .map_or_else(|_| req_addr.to_string(), |a| a.to_string());
                self.record_audit(
                    OsEffectKind::NetBindLoopback,
                    AuditDecision::Allowed,
                    bound_label,
                    0,
                    None,
                );
                Ok(listener)
            }
            Err(err) => {
                self.record_audit(
                    OsEffectKind::NetBindLoopback,
                    AuditDecision::Denied,
                    req_addr.to_string(),
                    0,
                    Some(err.to_string()),
                );
                Err(OsIoError::Io(err))
            }
        }
    }

    /// Connects a real TCP stream strictly to a loopback [`SocketAddr`] with bounded timeouts.
    pub fn tcp_connect_loopback(&mut self, addr: SocketAddr) -> Result<TcpStream, OsIoError> {
        if !self.capabilities.net_loopback {
            self.record_audit(
                OsEffectKind::NetConnectLoopback,
                AuditDecision::Denied,
                addr.to_string(),
                0,
                Some(String::from("net_loopback capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("net_loopback"));
        }

        if !addr.ip().is_loopback() {
            let err = OsIoError::NonLoopbackAddress(addr);
            self.record_audit(
                OsEffectKind::NetConnectLoopback,
                AuditDecision::Denied,
                addr.to_string(),
                0,
                Some(err.to_string()),
            );
            return Err(err);
        }

        let stream = match TcpStream::connect_timeout(&addr, self.limits.tcp_connect_timeout) {
            Ok(s) => s,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::NetConnectLoopback,
                    AuditDecision::Denied,
                    addr.to_string(),
                    0,
                    Some(err.to_string()),
                );
                return Err(OsIoError::Io(err));
            }
        };

        if let Err(err) = stream
            .set_read_timeout(Some(self.limits.tcp_read_timeout))
            .and_then(|()| stream.set_write_timeout(Some(self.limits.tcp_write_timeout)))
        {
            self.record_audit(
                OsEffectKind::NetConnectLoopback,
                AuditDecision::Denied,
                addr.to_string(),
                0,
                Some(err.to_string()),
            );
            return Err(OsIoError::Io(err));
        }

        self.record_audit(
            OsEffectKind::NetConnectLoopback,
            AuditDecision::Allowed,
            addr.to_string(),
            0,
            None,
        );
        Ok(stream)
    }

    /// Executes a bounded loopback TCP request/response exchange.
    ///
    /// Writes `request`, half-closes the write side (`Shutdown::Write`), and reads
    /// the peer response up to `limits.max_tcp_payload_bytes`.
    pub fn tcp_exchange(
        &mut self,
        addr: SocketAddr,
        request: &[u8],
    ) -> Result<Vec<u8>, OsIoError> {
        if !self.capabilities.net_loopback {
            self.record_audit(
                OsEffectKind::NetExchange,
                AuditDecision::Denied,
                addr.to_string(),
                0,
                Some(String::from("net_loopback capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("net_loopback"));
        }

        if !addr.ip().is_loopback() {
            let err = OsIoError::NonLoopbackAddress(addr);
            self.record_audit(
                OsEffectKind::NetExchange,
                AuditDecision::Denied,
                addr.to_string(),
                0,
                Some(err.to_string()),
            );
            return Err(err);
        }

        let cap = self.limits.max_tcp_payload_bytes;
        if request.len() > cap {
            let err = OsIoError::PayloadTooLarge { limit: cap, actual: request.len() };
            self.record_audit(
                OsEffectKind::NetExchange,
                AuditDecision::Denied,
                addr.to_string(),
                request.len(),
                Some(err.to_string()),
            );
            return Err(err);
        }

        let mut stream = match TcpStream::connect_timeout(&addr, self.limits.tcp_connect_timeout) {
            Ok(s) => s,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::NetExchange,
                    AuditDecision::Denied,
                    addr.to_string(),
                    0,
                    Some(err.to_string()),
                );
                return Err(OsIoError::Io(err));
            }
        };

        let exchange_res = (|| -> io::Result<Vec<u8>> {
            stream.set_read_timeout(Some(self.limits.tcp_read_timeout))?;
            stream.set_write_timeout(Some(self.limits.tcp_write_timeout))?;
            stream.write_all(request)?;
            stream.flush()?;
            stream.shutdown(Shutdown::Write)?;

            let mut response = Vec::new();
            stream.take((cap as u64).saturating_add(1)).read_to_end(&mut response)?;
            Ok(response)
        })();

        let response = match exchange_res {
            Ok(resp) => resp,
            Err(err) => {
                self.record_audit(
                    OsEffectKind::NetExchange,
                    AuditDecision::Denied,
                    addr.to_string(),
                    request.len(),
                    Some(err.to_string()),
                );
                return Err(OsIoError::Io(err));
            }
        };

        if response.len() > cap {
            let err = OsIoError::PayloadTooLarge { limit: cap, actual: response.len() };
            self.record_audit(
                OsEffectKind::NetExchange,
                AuditDecision::Denied,
                addr.to_string(),
                response.len(),
                Some(err.to_string()),
            );
            return Err(err);
        }

        self.record_audit(
            OsEffectKind::NetExchange,
            AuditDecision::Allowed,
            addr.to_string(),
            request.len().saturating_add(response.len()),
            None,
        );
        Ok(response)
    }

    /// Queries the real OS monotonic clock (`Instant::now`).
    pub fn clock_monotonic_now(&mut self) -> Result<Instant, OsIoError> {
        if !self.capabilities.clock_monotonic {
            self.record_audit(
                OsEffectKind::ClockMonotonic,
                AuditDecision::Denied,
                "clock.monotonic",
                0,
                Some(String::from("clock_monotonic capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("clock_monotonic"));
        }

        let now = Instant::now();
        self.record_audit(
            OsEffectKind::ClockMonotonic,
            AuditDecision::Allowed,
            "clock.monotonic",
            0,
            None,
        );
        Ok(now)
    }

    /// Returns monotonic elapsed [`Duration`] since [`OsIoHost`] creation.
    pub fn clock_monotonic_elapsed(&mut self) -> Result<Duration, OsIoError> {
        let now = self.clock_monotonic_now()?;
        Ok(now.saturating_duration_since(self.boot_instant))
    }

    /// Queries the real OS wall clock (`SystemTime::now`).
    pub fn clock_wall_now(&mut self) -> Result<SystemTime, OsIoError> {
        if !self.capabilities.clock_wall {
            self.record_audit(
                OsEffectKind::ClockWall,
                AuditDecision::Denied,
                "clock.wall",
                0,
                Some(String::from("clock_wall capability denied")),
            );
            return Err(OsIoError::CapabilityDenied("clock_wall"));
        }

        let now = SystemTime::now();
        self.record_audit(
            OsEffectKind::ClockWall,
            AuditDecision::Allowed,
            "clock.wall",
            0,
            None,
        );
        Ok(now)
    }

    /// Returns wall-clock nanoseconds elapsed since `UNIX_EPOCH`.
    pub fn clock_wall_unix_nanos(&mut self) -> Result<u128, OsIoError> {
        let now = self.clock_wall_now()?;
        let dur = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
        Ok(dur.as_nanos())
    }
}

fn canonical_sandbox_root(root: &Path) -> Result<PathBuf, OsIoError> {
    let canon = fs::canonicalize(root)?;
    if !canon.is_dir() {
        return Err(OsIoError::PathTraversal(format!(
            "sandbox root `{}` is not a directory",
            root.display()
        )));
    }
    Ok(canon)
}

fn sanitize_relative_path(path: &Path) -> Result<PathBuf, OsIoError> {
    if path.as_os_str().is_empty() {
        return Err(OsIoError::PathTraversal(String::from("empty path is not permitted")));
    }
    if path.to_string_lossy().contains('\0') {
        return Err(OsIoError::PathTraversal(String::from(
            "NUL byte in path is not permitted",
        )));
    }

    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(OsIoError::PathTraversal(format!(
                    "parent traversal `..` rejected in `{}`",
                    path.display()
                )));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(OsIoError::PathTraversal(format!(
                    "absolute path rejected: `{}`",
                    path.display()
                )));
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(OsIoError::PathTraversal(format!(
            "path `{}` resolves to sandbox root itself",
            path.display()
        )));
    }

    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    struct TempSandbox {
        dir: PathBuf,
    }

    impl TempSandbox {
        fn new(label: &str) -> Self {
            let id = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "gift_os_runtime_{}_{}_{}",
                label,
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp sandbox dir");
            Self { dir }
        }

        fn path(&self) -> &Path {
            &self.dir
        }
    }

    impl Drop for TempSandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn default_capabilities_are_fail_closed() {
        let sandbox = TempSandbox::new("default_closed");
        let host = OsIoHost::new(sandbox.path());
        assert_eq!(host.capabilities(), OsCapabilities::deny_all());
        assert_eq!(host.capabilities().to_bits(), 0);
        assert!(!host.capabilities().net_loopback);
        assert!(!host.capabilities().fs_read);
        assert!(!host.capabilities().fs_write);
        assert!(!host.capabilities().clock_monotonic);
        assert!(!host.capabilities().clock_wall);
    }

    #[test]
    fn capability_bitmask_roundtrip_and_gate_bridge() {
        let custom = OsCapabilities::deny_all()
            .with_net_loopback(true)
            .with_fs_read(true)
            .with_clock_monotonic(true);
        let bits = custom.to_bits();
        assert_eq!(bits, CAP_BIT_NET_LOOPBACK | CAP_BIT_FS_READ | CAP_BIT_CLOCK_MONOTONIC);
        assert_eq!(OsCapabilities::from_bits(bits), custom);

        let all = OsCapabilities::allow_all();
        assert_eq!(OsCapabilities::from_bits(all.to_bits()), all);

        let mut gate = CapabilityGate::deny_all();
        gate.grant(CapFlag::AllowNet);
        gate.grant(CapFlag::AllowClock);
        let from_gate = OsCapabilities::from_capability_gate(&gate);
        assert!(from_gate.net_loopback);
        assert!(!from_gate.fs_read);
        assert!(!from_gate.fs_write);
        assert!(from_gate.clock_monotonic);
        assert!(from_gate.clock_wall);

        let roundtrip_gate = from_gate.to_capability_gate();
        assert!(roundtrip_gate.check_module_access("std.net").is_ok());
        assert!(roundtrip_gate.check_module_access("std.time").is_ok());
        assert!(roundtrip_gate.check_module_access("std.fs").is_err());

        let vm_err = OsIoError::CapabilityDenied("fs_read").to_vm_error();
        assert!(matches!(vm_err, VmError::CapabilityDenied(_)));
    }

    #[test]
    fn fail_closed_denies_net_fs_and_clock_and_records_audit() {
        let sandbox = TempSandbox::new("fail_closed");
        let mut host = OsIoHost::new(sandbox.path());
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 8080));

        assert!(matches!(
            host.tcp_bind_loopback(0),
            Err(OsIoError::CapabilityDenied("net_loopback"))
        ));
        assert!(matches!(
            host.tcp_connect_loopback(addr),
            Err(OsIoError::CapabilityDenied("net_loopback"))
        ));
        assert!(matches!(
            host.tcp_exchange(addr, b"ping"),
            Err(OsIoError::CapabilityDenied("net_loopback"))
        ));
        assert!(matches!(
            host.fs_read_file("hello.txt"),
            Err(OsIoError::CapabilityDenied("fs_read"))
        ));
        assert!(matches!(
            host.fs_write_file_atomic("hello.txt", b"data"),
            Err(OsIoError::CapabilityDenied("fs_write"))
        ));
        assert!(matches!(
            host.clock_monotonic_now(),
            Err(OsIoError::CapabilityDenied("clock_monotonic"))
        ));
        assert!(matches!(
            host.clock_wall_now(),
            Err(OsIoError::CapabilityDenied("clock_wall"))
        ));

        let log = host.audit_log();
        assert_eq!(log.len(), 7);
        for (i, entry) in log.iter().enumerate() {
            assert_eq!(entry.seq, (i as u64) + 1);
            assert_eq!(entry.decision, AuditDecision::Denied);
            assert!(entry.reason.is_some());
        }
        assert_eq!(log[0].effect, OsEffectKind::NetBindLoopback);
        assert_eq!(log[1].effect, OsEffectKind::NetConnectLoopback);
        assert_eq!(log[2].effect, OsEffectKind::NetExchange);
        assert_eq!(log[3].effect, OsEffectKind::FsReadFile);
        assert_eq!(log[4].effect, OsEffectKind::FsWriteFileAtomic);
        assert_eq!(log[5].effect, OsEffectKind::ClockMonotonic);
        assert_eq!(log[6].effect, OsEffectKind::ClockWall);
    }

    #[test]
    fn atomic_file_write_and_read_roundtrip() {
        let sandbox = TempSandbox::new("atomic_rw");
        let mut host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_fs_read(true).with_fs_write(true));

        let payload_v1 = b"gift-runtime atomic write v1";
        let written = host
            .fs_write_file_atomic("nested/state/config.bin", payload_v1)
            .expect("atomic write v1");
        assert_eq!(written, payload_v1.len());

        let read_v1 = host.fs_read_file("nested/state/config.bin").expect("read v1");
        assert_eq!(read_v1, payload_v1);

        let payload_v2 = b"updated atomic payload v2!";
        let written2 = host
            .fs_write_file_atomic("nested/state/config.bin", payload_v2)
            .expect("atomic write v2");
        assert_eq!(written2, payload_v2.len());

        let read_v2 = host.fs_read_file("nested/state/config.bin").expect("read v2");
        assert_eq!(read_v2, payload_v2);

        // Verify no leftover temp files remain in the target directory.
        let entries: Vec<String> = fs::read_dir(sandbox.path().join("nested/state"))
            .expect("read dir")
            .map(|e| e.expect("dir entry").file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![String::from("config.bin")]);

        assert_eq!(host.audit_log().len(), 4);
        assert!(host.audit_log().iter().all(|e| e.decision == AuditDecision::Allowed));
        assert_eq!(host.audit_log()[0].bytes, payload_v1.len());
        assert_eq!(host.audit_log()[3].bytes, payload_v2.len());
    }

    #[test]
    fn path_traversal_rejects_parent_dir_and_absolute_escapes() {
        let sandbox = TempSandbox::new("traversal");
        let mut host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_fs_read(true).with_fs_write(true));

        let bad_paths = ["../escape.txt", "sub/../../escape.txt", "/etc/passwd", "", "."];
        for bad in bad_paths {
            assert!(
                matches!(host.fs_read_file(bad), Err(OsIoError::PathTraversal(_))),
                "expected PathTraversal on read for `{bad}`"
            );
            assert!(
                matches!(
                    host.fs_write_file_atomic(bad, b"pwned"),
                    Err(OsIoError::PathTraversal(_))
                ),
                "expected PathTraversal on write for `{bad}`"
            );
        }

        assert_eq!(host.audit_log().len(), bad_paths.len() * 2);
        assert!(host.audit_log().iter().all(|e| e.decision == AuditDecision::Denied));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_rejected_for_read_and_write() {
        use std::os::unix::fs::symlink;

        let outside = TempSandbox::new("outside");
        let sandbox = TempSandbox::new("sandbox_sym");
        let secret_path = outside.path().join("secret.txt");
        fs::write(&secret_path, b"top-secret-outside").expect("write outside file");

        // File symlink inside sandbox pointing outside.
        let file_link = sandbox.path().join("escape_file.txt");
        symlink(&secret_path, &file_link).expect("create file symlink");

        // Directory symlink inside sandbox pointing outside.
        let dir_link = sandbox.path().join("escape_dir");
        symlink(outside.path(), &dir_link).expect("create dir symlink");

        let mut host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_fs_read(true).with_fs_write(true));

        assert!(matches!(
            host.fs_read_file("escape_file.txt"),
            Err(OsIoError::PathTraversal(_))
        ));
        assert!(matches!(
            host.fs_read_file("escape_dir/secret.txt"),
            Err(OsIoError::PathTraversal(_))
        ));
        assert!(matches!(
            host.fs_write_file_atomic("escape_file.txt", b"overwrite"),
            Err(OsIoError::PathTraversal(_))
        ));
        assert!(matches!(
            host.fs_write_file_atomic("escape_dir/injected.txt", b"inject"),
            Err(OsIoError::PathTraversal(_))
        ));

        // Confirm outside state was completely untouched.
        assert_eq!(fs::read(&secret_path).expect("read secret"), b"top-secret-outside");
        assert!(!outside.path().join("injected.txt").exists());
        assert_eq!(host.audit_log().len(), 4);
        assert!(host.audit_log().iter().all(|e| e.decision == AuditDecision::Denied));
    }

    #[test]
    fn live_tcp_loopback_echo_client_server() {
        let sandbox = TempSandbox::new("tcp_echo");
        let mut server_host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true));
        let listener = server_host.tcp_bind_loopback(0).expect("bind loopback");
        let addr = listener.local_addr().expect("listener addr");
        assert!(addr.ip().is_loopback());

        let server_handle = thread::spawn(move || {
            let (mut stream, _peer) = listener.accept().expect("accept client");
            let mut req = Vec::new();
            stream.read_to_end(&mut req).expect("read request");
            let mut resp = b"echo:".to_vec();
            resp.extend_from_slice(&req);
            stream.write_all(&resp).expect("write echo");
            stream.flush().expect("flush echo");
        });

        let mut client_host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true));
        let payload = b"hello-gift-loopback-25";
        let reply = client_host.tcp_exchange(addr, payload).expect("tcp exchange");
        assert_eq!(reply, b"echo:hello-gift-loopback-25");

        server_handle.join().expect("join echo server");

        assert_eq!(server_host.audit_log().len(), 1);
        assert_eq!(server_host.audit_log()[0].effect, OsEffectKind::NetBindLoopback);
        assert_eq!(server_host.audit_log()[0].decision, AuditDecision::Allowed);

        assert_eq!(client_host.audit_log().len(), 1);
        assert_eq!(client_host.audit_log()[0].effect, OsEffectKind::NetExchange);
        assert_eq!(client_host.audit_log()[0].decision, AuditDecision::Allowed);
        assert_eq!(client_host.audit_log()[0].bytes, payload.len() + reply.len());
    }

    #[test]
    fn tcp_rejects_non_loopback_and_oversized_payloads() {
        let sandbox = TempSandbox::new("tcp_bounds");
        let limits = OsIoLimits {
            max_tcp_payload_bytes: 16,
            ..OsIoLimits::default()
        };
        let mut host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true))
            .with_limits(limits);

        // Non-loopback TEST-NET-1 IP must be rejected before touching the network.
        let external = SocketAddr::from(([192, 0, 2, 1], 80));
        assert!(matches!(
            host.tcp_connect_loopback(external),
            Err(OsIoError::NonLoopbackAddress(a)) if a == external
        ));
        assert!(matches!(
            host.tcp_exchange(external, b"hi"),
            Err(OsIoError::NonLoopbackAddress(a)) if a == external
        ));

        // Oversized request rejected locally.
        let listener = host.tcp_bind_loopback(0).expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        assert!(matches!(
            host.tcp_exchange(addr, &[b'x'; 32]),
            Err(OsIoError::PayloadTooLarge { limit: 16, actual: 32 })
        ));

        // Oversized response from live loopback server rejected on receive.
        let server_handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut req = Vec::new();
            let _ = stream.read_to_end(&mut req);
            let _ = stream.write_all(&[b'y'; 64]);
            let _ = stream.flush();
        });
        assert!(matches!(
            host.tcp_exchange(addr, b"small"),
            Err(OsIoError::PayloadTooLarge { limit: 16, actual: 17 })
        ));
        server_handle.join().expect("join server");
    }

    #[test]
    fn clock_monotonic_and_wall_queries_are_independently_gated() {
        let sandbox = TempSandbox::new("clocks");
        let mut mono_only = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_clock_monotonic(true));
        let t0 = mono_only.clock_monotonic_now().expect("monotonic t0");
        let t1 = mono_only.clock_monotonic_now().expect("monotonic t1");
        assert!(t1 >= t0);
        let _elapsed = mono_only.clock_monotonic_elapsed().expect("monotonic elapsed");
        assert!(matches!(
            mono_only.clock_wall_now(),
            Err(OsIoError::CapabilityDenied("clock_wall"))
        ));

        let mut wall_only = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_clock_wall(true));
        let wall = wall_only.clock_wall_now().expect("wall now");
        assert!(wall.duration_since(UNIX_EPOCH).is_ok());
        assert!(wall_only.clock_wall_unix_nanos().expect("unix nanos") > 0);
        assert!(matches!(
            wall_only.clock_monotonic_now(),
            Err(OsIoError::CapabilityDenied("clock_monotonic"))
        ));
    }

    #[test]
    fn audit_ring_buffer_bounds_capacity_and_tracks_dropped() {
        let sandbox = TempSandbox::new("audit_ring");
        let limits = OsIoLimits {
            max_audit_entries: 3,
            ..OsIoLimits::default()
        };
        let mut host = OsIoHost::new(sandbox.path())
            .with_capabilities(OsCapabilities::deny_all().with_clock_monotonic(true))
            .with_limits(limits);

        let _ = host.clock_monotonic_now(); // seq 1 (Allowed)
        let _ = host.clock_wall_now(); // seq 2 (Denied)
        let _ = host.fs_read_file("a.txt"); // seq 3 (Denied)
        let _ = host.clock_monotonic_now(); // seq 4 (Allowed) -> evicts seq 1
        let _ = host.tcp_bind_loopback(0); // seq 5 (Denied) -> evicts seq 2

        assert_eq!(host.audit_dropped_count(), 2);
        let seqs: Vec<u64> = host.audit_log().iter().map(|e| e.seq).collect();
        assert_eq!(seqs, vec![3, 4, 5]);
        assert_eq!(host.audit_log()[0].decision, AuditDecision::Denied);
        assert_eq!(host.audit_log()[1].decision, AuditDecision::Allowed);
        assert_eq!(host.audit_log()[2].decision, AuditDecision::Denied);
    }
}
