// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Production capability-gated real OS I/O host adapter (`OsIoHost`).
//!
//! Enforces fail-closed capability bitmask gating (`OsCapabilities`), strict
//! canonical path-traversal and symlink-escape sandboxing under `sandbox_root`,
//! loopback-only bounded TCP I/O, monotonic/wall clock queries, and a bounded
//! structured `AuditEntry` ring buffer recording every allowed and denied call.

use std::collections::VecDeque;
use std::collections::hash_map::RandomState;
use std::fmt;
use std::fs::{self, Metadata, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gift_ir::hash::{Sha256, ct_eq_digest, sha256};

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
        Self::from_bits(0)
    }

    /// Returns a capability set with all OS host capabilities granted.
    #[must_use]
    pub const fn allow_all() -> Self {
        Self::from_bits(
            CAP_BIT_NET_LOOPBACK
                | CAP_BIT_FS_READ
                | CAP_BIT_FS_WRITE
                | CAP_BIT_CLOCK_MONOTONIC
                | CAP_BIT_CLOCK_WALL,
        )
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
        let flags = [
            (self.net_loopback, CAP_BIT_NET_LOOPBACK),
            (self.fs_read, CAP_BIT_FS_READ),
            (self.fs_write, CAP_BIT_FS_WRITE),
            (self.clock_monotonic, CAP_BIT_CLOCK_MONOTONIC),
            (self.clock_wall, CAP_BIT_CLOCK_WALL),
        ];
        let (mut bits, mut i) = (0u8, 0);
        while i < flags.len() {
            if flags[i].0 {
                bits |= flags[i].1;
            }
            i += 1;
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
        for (enabled, flag) in [
            (self.net_loopback, CapFlag::AllowNet),
            (self.fs_read || self.fs_write, CapFlag::AllowFs),
            (self.clock_monotonic || self.clock_wall, CapFlag::AllowClock),
        ] {
            if enabled {
                gate.grant(flag);
            }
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

/// Independent filesystem permission kind checked by [`OsIoHost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsAccessKind {
    /// Read-only filesystem access (`CAP_BIT_FS_READ`).
    FsRead,
    /// Atomic filesystem write access (`CAP_BIT_FS_WRITE`).
    FsWrite,
}

/// Explicit SSRF network host policy enforced by [`OsIoHost`].
///
/// By default ([`NetHostPolicy::default`]), loopback (`127.0.0.0/8`, `::1`),
/// link-local / cloud metadata (`169.254.0.0/16`, `fe80::/10`), unspecified
/// (`0.0.0.0`, `::`), and their IPv4-mapped IPv6 equivalents are explicitly
/// blocked unless permitted by policy.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetHostPolicy {
    /// Explicitly permit loopback targets (`127.0.0.0/8`, `::1`).
    pub allow_loopback: bool,
    /// Explicitly permit link-local / cloud IMDS metadata targets (`169.254.0.0/16`, `fe80::/10`).
    pub allow_link_local_metadata: bool,
    /// Explicitly permit unspecified targets (`0.0.0.0`, `::`).
    pub allow_unspecified: bool,
    /// Optional explicit per-socket allowlist overriding SSRF defaults for exact endpoints.
    pub allowed_addrs: Vec<SocketAddr>,
    /// Whether this policy was explicitly configured to restrict `tcp_connect_loopback`/`tcp_exchange`.
    strict_loopback_policy: bool,
}

impl NetHostPolicy {
    /// Creates a fail-closed SSRF policy blocking loopback, metadata, and unspecified addresses.
    #[must_use]
    pub fn deny_ssrf_defaults() -> Self {
        Self {
            allow_loopback: false,
            allow_link_local_metadata: false,
            allow_unspecified: false,
            allowed_addrs: Vec::new(),
            strict_loopback_policy: true,
        }
    }

    /// Explicitly allows or denies loopback addresses (`127.0.0.0/8`, `::1`).
    #[must_use]
    pub fn with_allow_loopback(mut self, allow: bool) -> Self {
        self.allow_loopback = allow;
        self.strict_loopback_policy = true;
        self
    }

    /// Explicitly allows or denies link-local / cloud metadata addresses (`169.254.0.0/16`, `fe80::/10`).
    #[must_use]
    pub fn with_allow_link_local_metadata(mut self, allow: bool) -> Self {
        self.allow_link_local_metadata = allow;
        self.strict_loopback_policy = true;
        self
    }

    /// Explicitly allows or denies unspecified addresses (`0.0.0.0`, `::`).
    #[must_use]
    pub fn with_allow_unspecified(mut self, allow: bool) -> Self {
        self.allow_unspecified = allow;
        self.strict_loopback_policy = true;
        self
    }

    /// Adds an exact [`SocketAddr`] to the explicit allowlist.
    #[must_use]
    pub fn with_allowed_addr(mut self, addr: SocketAddr) -> Self {
        if !self.allowed_addrs.contains(&addr) {
            self.allowed_addrs.push(addr);
        }
        self.strict_loopback_policy = true;
        self
    }

    /// Returns `true` if `addr` is explicitly listed in `allowed_addrs`.
    #[must_use]
    pub fn is_addr_explicitly_allowed(&self, addr: SocketAddr) -> bool {
        self.allowed_addrs.contains(&addr)
    }
}

/// Validates a network target [`SocketAddr`] against SSRF protections in `policy`.
///
/// Unwraps IPv4-mapped IPv6 addresses (`::ffff:0:0/96`) before classification and
/// blocks loopback (`127.0.0.0/8`, `::1`), link-local / metadata (`169.254.0.0/16`,
/// `fe80::/10`), and unspecified (`0.0.0.0`, `::`) addresses unless explicitly
/// allowed by `policy`.
///
/// # Errors
/// Returns [`OsIoError::CapabilityDenied`] when the address falls in a blocked SSRF range.
pub fn validate_net_host_addr(addr: SocketAddr, policy: &NetHostPolicy) -> Result<(), OsIoError> {
    if policy.is_addr_explicitly_allowed(addr) {
        return Ok(());
    }
    let normalized_ip = normalize_ip(addr.ip());
    match normalized_ip {
        IpAddr::V4(v4) => {
            if v4.is_unspecified() && !policy.allow_unspecified {
                return Err(OsIoError::CapabilityDenied("net_ssrf_unspecified"));
            }
            if v4.is_loopback() && !policy.allow_loopback {
                return Err(OsIoError::CapabilityDenied("net_ssrf_loopback"));
            }
            if v4.is_link_local() && !policy.allow_link_local_metadata {
                return Err(OsIoError::CapabilityDenied("net_ssrf_metadata"));
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_unspecified() && !policy.allow_unspecified {
                return Err(OsIoError::CapabilityDenied("net_ssrf_unspecified"));
            }
            if v6.is_loopback() && !policy.allow_loopback {
                return Err(OsIoError::CapabilityDenied("net_ssrf_loopback"));
            }
            if is_ipv6_link_local(v6) && !policy.allow_link_local_metadata {
                return Err(OsIoError::CapabilityDenied("net_ssrf_metadata"));
            }
        }
    }
    Ok(())
}

fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
    }
}

const fn is_ipv6_link_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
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
    net_policy: NetHostPolicy,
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
            net_policy: NetHostPolicy::default(),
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

    /// Configures an explicit SSRF [`NetHostPolicy`] governing network host validation.
    #[must_use]
    pub fn with_net_policy(mut self, net_policy: NetHostPolicy) -> Self {
        self.net_policy = net_policy;
        self
    }

    /// Returns the active capability bitmask.
    #[must_use]
    pub const fn capabilities(&self) -> OsCapabilities {
        self.capabilities
    }

    /// Returns the active SSRF [`NetHostPolicy`].
    #[must_use]
    pub const fn net_policy(&self) -> &NetHostPolicy {
        &self.net_policy
    }

    /// Independently checks [`FsAccessKind::FsRead`] or [`FsAccessKind::FsWrite`] permission.
    ///
    /// # Errors
    /// Returns [`OsIoError::CapabilityDenied`] if the requested filesystem access bit is unset.
    pub const fn check_fs_permission(&self, access: FsAccessKind) -> Result<(), OsIoError> {
        match access {
            FsAccessKind::FsRead => require_cap(self.capabilities.fs_read, "fs_read"),
            FsAccessKind::FsWrite => require_cap(self.capabilities.fs_write, "fs_write"),
        }
    }

    /// Validates a network destination [`SocketAddr`] against the active SSRF [`NetHostPolicy`].
    ///
    /// # Errors
    /// Returns [`OsIoError::CapabilityDenied`] if the address is blocked by SSRF policy.
    pub fn validate_network_host(&self, addr: SocketAddr) -> Result<(), OsIoError> {
        validate_net_host_addr(addr, &self.net_policy)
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

    fn audit_op<T>(
        &mut self,
        effect: OsEffectKind,
        target: impl Into<String>,
        res: Result<(T, usize), OsIoError>,
    ) -> Result<T, OsIoError> {
        match res {
            Ok((val, bytes)) => {
                self.record_audit(effect, AuditDecision::Allowed, target, bytes, None);
                Ok(val)
            }
            Err(err) => {
                let bytes = match &err {
                    OsIoError::PayloadTooLarge { actual, .. } => *actual,
                    _ => 0,
                };
                self.record_audit(
                    effect,
                    AuditDecision::Denied,
                    target,
                    bytes,
                    Some(err.to_string()),
                );
                Err(err)
            }
        }
    }

    fn connect_loopback_stream(&self, addr: SocketAddr) -> Result<TcpStream, OsIoError> {
        let stream = TcpStream::connect_timeout(&addr, self.limits.tcp_connect_timeout)?;
        stream.set_read_timeout(Some(self.limits.tcp_read_timeout))?;
        stream.set_write_timeout(Some(self.limits.tcp_write_timeout))?;
        Ok(stream)
    }

    /// Reads a file strictly inside `sandbox_root`.
    ///
    /// Independently enforces `FsRead` capability, rejects `..` traversal, absolute paths,
    /// any symlink component along the path, non-regular files (directories/FIFOs/devices),
    /// hardlink escapes (`nlink > 1` on Unix), post-open identity swaps, and files exceeding
    /// `max_file_bytes`.
    ///
    /// # Errors
    /// Returns [`OsIoError`] on capability denial, sandbox/symlink/hardlink violation,
    /// payload cap overflow, or OS I/O failure.
    pub fn fs_read_file(&mut self, rel_path: impl AsRef<Path>) -> Result<Vec<u8>, OsIoError> {
        let rel = rel_path.as_ref();
        let target_label = rel.display().to_string();
        let res = (|| -> Result<(Vec<u8>, usize), OsIoError> {
            self.check_fs_permission(FsAccessKind::FsRead)?;
            let clean_rel = sanitize_relative_path(rel)?;
            let canon_root = canonical_sandbox_root(&self.sandbox_root)?;
            let target_path = verify_no_symlinks_in_path(&canon_root, &clean_rel, rel)?;
            let canon_target = fs::canonicalize(&target_path)?;
            if !canon_target.starts_with(&canon_root) {
                return Err(OsIoError::PathTraversal(format!(
                    "canonical path `{}` escapes sandbox root",
                    rel.display()
                )));
            }
            // Reject directories and non-regular targets before `File::open` (Windows returns PermissionDenied on dirs).
            let pre_lstat = fs::symlink_metadata(&canon_target)?;
            verify_regular_unlinked_file_meta(&pre_lstat, rel)?;
            let file = fs::File::open(&canon_target)?;
            let handle_meta = file.metadata()?;
            verify_regular_unlinked_file_meta(&handle_meta, rel)?;
            // Post-open TOCTOU guard: re-verify lstat, sandbox containment, and (dev, ino) identity.
            let post_lstat = fs::symlink_metadata(&canon_target)?;
            if post_lstat.file_type().is_symlink() {
                return Err(OsIoError::PathTraversal(format!(
                    "post-open symlink swap detected for `{}`",
                    rel.display()
                )));
            }
            verify_regular_unlinked_file_meta(&post_lstat, rel)?;
            verify_same_file_identity(&handle_meta, &post_lstat, rel)?;
            if !fs::canonicalize(&canon_target)?.starts_with(&canon_root) {
                return Err(OsIoError::PathTraversal(format!(
                    "post-open canonical path `{}` escapes sandbox root",
                    rel.display()
                )));
            }
            let limit = self.limits.max_file_bytes;
            if handle_meta.len() > limit as u64 {
                return Err(OsIoError::PayloadTooLarge {
                    limit,
                    actual: usize::try_from(handle_meta.len()).unwrap_or(usize::MAX),
                });
            }
            let mut buf = Vec::new();
            file.take((limit as u64).saturating_add(1))
                .read_to_end(&mut buf)?;
            if buf.len() > limit {
                return Err(OsIoError::PayloadTooLarge {
                    limit,
                    actual: buf.len(),
                });
            }
            let len = buf.len();
            Ok((buf, len))
        })();
        self.audit_op(OsEffectKind::FsReadFile, target_label, res)
    }

    /// Atomically writes `data` to `rel_path` strictly inside `sandbox_root`.
    ///
    /// Independently enforces `FsWrite` capability, rejects any symlink component,
    /// writes to an unpredictable temporary sibling file in the verified parent directory,
    /// verifies opened handle metadata (`is_file`, Unix `nlink <= 1`), performs pre-write
    /// and post-write dual parent sandbox boundary checks, calls `sync_all`, and atomically
    /// renames it into place.
    ///
    /// # Errors
    /// Returns [`OsIoError`] on capability denial, sandbox/symlink/hardlink violation,
    /// payload cap overflow, or OS I/O failure.
    pub fn fs_write_file_atomic(
        &mut self,
        rel_path: impl AsRef<Path>,
        data: &[u8],
    ) -> Result<usize, OsIoError> {
        let rel = rel_path.as_ref();
        let target_label = rel.display().to_string();
        let res = (|| -> Result<(usize, usize), OsIoError> {
            self.check_fs_permission(FsAccessKind::FsWrite)?;
            let limit = self.limits.max_file_bytes;
            if data.len() > limit {
                return Err(OsIoError::PayloadTooLarge {
                    limit,
                    actual: data.len(),
                });
            }
            let clean_rel = sanitize_relative_path(rel)?;
            let file_name = clean_rel.file_name().ok_or_else(|| {
                OsIoError::PathTraversal(String::from("target path has no file name"))
            })?;
            let canon_root = canonical_sandbox_root(&self.sandbox_root)?;
            let canon_parent = resolve_or_create_parent(&canon_root, &clean_rel, rel)?;
            let pre_parent_meta = verify_dir_within_sandbox(&canon_root, &canon_parent, rel)?;
            let final_path = canon_parent.join(file_name);
            verify_optional_target_writable(&final_path, rel)?;

            let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let nonce = generate_tmp_nonce(self.boot_instant, seq);
            let tmp_path = canon_parent.join(format!(
                ".gift_tmp_{}_{}_{:016x}",
                std::process::id(),
                seq,
                nonce
            ));

            let write_res = (|| -> Result<(), OsIoError> {
                let mut tmp_file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&tmp_path)?;
                let tmp_meta = tmp_file.metadata()?;
                verify_regular_unlinked_file_meta(&tmp_meta, rel)?;
                tmp_file.write_all(data)?;
                tmp_file.sync_all()?;
                drop(tmp_file);

                // Pre-rename dual verification of parent directory and target.
                let pre_rename_parent_meta =
                    verify_dir_within_sandbox(&canon_root, &canon_parent, rel)?;
                verify_same_file_identity(&pre_parent_meta, &pre_rename_parent_meta, rel)?;
                verify_optional_target_writable(&final_path, rel)?;
                let tmp_lstat = fs::symlink_metadata(&tmp_path)?;
                if tmp_lstat.file_type().is_symlink() {
                    return Err(OsIoError::PathTraversal(format!(
                        "temporary staging file swapped with symlink for `{}`",
                        rel.display()
                    )));
                }
                verify_regular_unlinked_file_meta(&tmp_lstat, rel)?;

                fs::rename(&tmp_path, &final_path)?;

                // Post-write dual verification of parent directory and final file.
                let post_parent_meta = verify_dir_within_sandbox(&canon_root, &canon_parent, rel)?;
                verify_same_file_identity(&pre_parent_meta, &post_parent_meta, rel)?;
                let post_final_lstat = fs::symlink_metadata(&final_path)?;
                if post_final_lstat.file_type().is_symlink() {
                    return Err(OsIoError::PathTraversal(format!(
                        "post-write symlink detected at target `{}`",
                        rel.display()
                    )));
                }
                verify_regular_unlinked_file_meta(&post_final_lstat, rel)?;
                if !fs::canonicalize(&final_path)?.starts_with(&canon_root) {
                    return Err(OsIoError::PathTraversal(format!(
                        "post-write canonical target `{}` escapes sandbox root",
                        rel.display()
                    )));
                }
                #[cfg(unix)]
                if let Ok(dir_fd) = fs::File::open(&canon_parent) {
                    let _ = dir_fd.sync_all();
                }
                Ok(())
            })();
            if let Err(err) = write_res {
                let _ = fs::remove_file(&tmp_path);
                return Err(err);
            }
            Ok((data.len(), data.len()))
        })();
        self.audit_op(OsEffectKind::FsWriteFileAtomic, target_label, res)
    }

    fn check_loopback_target(&self, addr: SocketAddr) -> Result<(), OsIoError> {
        require_cap(self.capabilities.net_loopback, "net_loopback")?;
        // Always reject non-loopback targets (including 169.254.0.0/16 metadata, 0.0.0.0, ::,
        // and IPv4-mapped IPv6 addresses) before touching the network.
        if !addr.ip().is_loopback() {
            return Err(OsIoError::NonLoopbackAddress(addr));
        }
        // When an explicit NetHostPolicy was attached, enforce it on loopback endpoints as well.
        if self.net_policy.strict_loopback_policy {
            validate_net_host_addr(addr, &self.net_policy)?;
        }
        Ok(())
    }

    /// Binds a real TCP listener strictly on `127.0.0.1:<port>`.
    ///
    /// # Errors
    /// Returns [`OsIoError`] if `net_loopback` is denied or binding fails.
    pub fn tcp_bind_loopback(&mut self, port: u16) -> Result<TcpListener, OsIoError> {
        let req_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut target = req_addr.to_string();
        let res = (|| -> Result<(TcpListener, usize), OsIoError> {
            require_cap(self.capabilities.net_loopback, "net_loopback")?;
            let listener = TcpListener::bind(req_addr)?;
            if let Ok(bound) = listener.local_addr() {
                target = bound.to_string();
            }
            Ok((listener, 0))
        })();
        self.audit_op(OsEffectKind::NetBindLoopback, target, res)
    }

    /// Connects a real TCP stream strictly to a loopback [`SocketAddr`] with bounded timeouts.
    ///
    /// # Errors
    /// Returns [`OsIoError`] on capability/SSRF policy denial, non-loopback target, or I/O error.
    pub fn tcp_connect_loopback(&mut self, addr: SocketAddr) -> Result<TcpStream, OsIoError> {
        let res = (|| -> Result<(TcpStream, usize), OsIoError> {
            self.check_loopback_target(addr)?;
            Ok((self.connect_loopback_stream(addr)?, 0))
        })();
        self.audit_op(OsEffectKind::NetConnectLoopback, addr.to_string(), res)
    }

    /// Executes a bounded loopback TCP request/response exchange.
    ///
    /// Writes `request`, half-closes the write side (`Shutdown::Write`), and reads
    /// the peer response up to `limits.max_tcp_payload_bytes`.
    ///
    /// # Errors
    /// Returns [`OsIoError`] on capability/SSRF policy denial, non-loopback target,
    /// payload cap overflow, or I/O error.
    pub fn tcp_exchange(&mut self, addr: SocketAddr, request: &[u8]) -> Result<Vec<u8>, OsIoError> {
        let res = (|| -> Result<(Vec<u8>, usize), OsIoError> {
            self.check_loopback_target(addr)?;
            let cap = self.limits.max_tcp_payload_bytes;
            if request.len() > cap {
                return Err(OsIoError::PayloadTooLarge {
                    limit: cap,
                    actual: request.len(),
                });
            }
            let mut stream = self.connect_loopback_stream(addr)?;
            stream.write_all(request)?;
            stream.flush()?;
            stream.shutdown(Shutdown::Write)?;

            let mut response = Vec::new();
            stream
                .take((cap as u64).saturating_add(1))
                .read_to_end(&mut response)?;
            if response.len() > cap {
                return Err(OsIoError::PayloadTooLarge {
                    limit: cap,
                    actual: response.len(),
                });
            }
            let total = request.len().saturating_add(response.len());
            Ok((response, total))
        })();
        self.audit_op(OsEffectKind::NetExchange, addr.to_string(), res)
    }

    /// Queries the real OS monotonic clock (`Instant::now`).
    ///
    /// # Errors
    /// Returns [`OsIoError::CapabilityDenied`] if `clock_monotonic` is denied.
    pub fn clock_monotonic_now(&mut self) -> Result<Instant, OsIoError> {
        let res = require_cap(self.capabilities.clock_monotonic, "clock_monotonic")
            .map(|()| (Instant::now(), 0));
        self.audit_op(OsEffectKind::ClockMonotonic, "clock.monotonic", res)
    }

    /// Returns monotonic elapsed [`Duration`] since [`OsIoHost`] creation.
    ///
    /// # Errors
    /// Returns [`OsIoError::CapabilityDenied`] if `clock_monotonic` is denied.
    pub fn clock_monotonic_elapsed(&mut self) -> Result<Duration, OsIoError> {
        Ok(self
            .clock_monotonic_now()?
            .saturating_duration_since(self.boot_instant))
    }

    /// Queries the real OS wall clock (`SystemTime::now`).
    ///
    /// # Errors
    /// Returns [`OsIoError::CapabilityDenied`] if `clock_wall` is denied.
    pub fn clock_wall_now(&mut self) -> Result<SystemTime, OsIoError> {
        let res = require_cap(self.capabilities.clock_wall, "clock_wall")
            .map(|()| (SystemTime::now(), 0));
        self.audit_op(OsEffectKind::ClockWall, "clock.wall", res)
    }

    /// Returns wall-clock nanoseconds elapsed since `UNIX_EPOCH`.
    ///
    /// # Errors
    /// Returns [`OsIoError::CapabilityDenied`] if `clock_wall` is denied.
    pub fn clock_wall_unix_nanos(&mut self) -> Result<u128, OsIoError> {
        Ok(self
            .clock_wall_now()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos())
    }
}

const fn require_cap(allowed: bool, cap: &'static str) -> Result<(), OsIoError> {
    if allowed {
        Ok(())
    } else {
        Err(OsIoError::CapabilityDenied(cap))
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

fn generate_tmp_nonce(boot_instant: Instant, seq: u64) -> u64 {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u64(seq);
    hasher.write_u128(boot_instant.elapsed().as_nanos());
    hasher.finish()
}

fn verify_regular_unlinked_file_meta(meta: &Metadata, orig_rel: &Path) -> Result<(), OsIoError> {
    if !meta.file_type().is_file() {
        return Err(OsIoError::PathTraversal(format!(
            "non-regular file (directory/FIFO/device/symlink) rejected for `{}`",
            orig_rel.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return Err(OsIoError::PathTraversal(format!(
                "hardlink escape rejected (nlink={}) for `{}`",
                meta.nlink(),
                orig_rel.display()
            )));
        }
    }
    Ok(())
}

fn verify_same_file_identity(
    before: &Metadata,
    after: &Metadata,
    orig_rel: &Path,
) -> Result<(), OsIoError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return Err(OsIoError::PathTraversal(format!(
                "TOCTOU inode swap detected for `{}`",
                orig_rel.display()
            )));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (before, after, orig_rel);
    }
    Ok(())
}

fn verify_dir_within_sandbox(
    canon_root: &Path,
    dir: &Path,
    orig_rel: &Path,
) -> Result<Metadata, OsIoError> {
    let lstat = fs::symlink_metadata(dir)?;
    if lstat.file_type().is_symlink() || !lstat.file_type().is_dir() {
        return Err(OsIoError::PathTraversal(format!(
            "parent directory is symlink or non-directory for `{}`",
            orig_rel.display()
        )));
    }
    let canon_dir = fs::canonicalize(dir)?;
    if !canon_dir.starts_with(canon_root) {
        return Err(OsIoError::PathTraversal(format!(
            "canonical parent escapes sandbox root for `{}`",
            orig_rel.display()
        )));
    }
    Ok(lstat)
}

fn verify_optional_target_writable(final_path: &Path, orig_rel: &Path) -> Result<(), OsIoError> {
    match fs::symlink_metadata(final_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(OsIoError::PathTraversal(format!(
                    "refusing atomic write over symlink target `{}`",
                    orig_rel.display()
                )));
            }
            verify_regular_unlinked_file_meta(&meta, orig_rel)?;
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(OsIoError::Io(err)),
    }
}

fn verify_no_symlinks_in_path(
    canon_root: &Path,
    clean_rel: &Path,
    orig_rel: &Path,
) -> Result<PathBuf, OsIoError> {
    let comps: Vec<_> = clean_rel.components().collect();
    let mut cur = canon_root.to_path_buf();
    for (idx, comp) in comps.iter().enumerate() {
        let Component::Normal(seg) = comp else {
            continue;
        };
        cur.push(seg);
        let meta = fs::symlink_metadata(&cur)?;
        if meta.file_type().is_symlink() {
            return Err(OsIoError::PathTraversal(format!(
                "symlink component rejected in `{}`",
                orig_rel.display()
            )));
        }
        let is_last = idx + 1 == comps.len();
        if !is_last && !meta.file_type().is_dir() {
            return Err(OsIoError::PathTraversal(format!(
                "non-directory ancestor rejected in `{}`",
                orig_rel.display()
            )));
        }
    }
    Ok(cur)
}

fn resolve_or_create_parent(
    canon_root: &Path,
    clean_rel: &Path,
    orig_rel: &Path,
) -> Result<PathBuf, OsIoError> {
    let mut cur_dir = canon_root.to_path_buf();
    if let Some(parent_rel) = clean_rel.parent() {
        for comp in parent_rel.components() {
            let Component::Normal(seg) = comp else {
                continue;
            };
            cur_dir.push(seg);
            match fs::symlink_metadata(&cur_dir) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(OsIoError::PathTraversal(format!(
                        "symlink ancestor component rejected in `{}`",
                        orig_rel.display()
                    )));
                }
                Ok(meta) if !meta.file_type().is_dir() => {
                    return Err(OsIoError::PathTraversal(format!(
                        "non-directory ancestor component rejected in `{}`",
                        orig_rel.display()
                    )));
                }
                Ok(_) => {
                    let _ = verify_dir_within_sandbox(canon_root, &cur_dir, orig_rel)?;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir(&cur_dir)?;
                    let _ = verify_dir_within_sandbox(canon_root, &cur_dir, orig_rel)?;
                }
                Err(err) => return Err(OsIoError::Io(err)),
            }
        }
    }
    let _ = verify_dir_within_sandbox(canon_root, &cur_dir, orig_rel)?;
    let canon_parent = fs::canonicalize(&cur_dir)?;
    if !canon_parent.starts_with(canon_root) {
        return Err(OsIoError::PathTraversal(format!(
            "canonical parent escapes sandbox root for `{}`",
            orig_rel.display()
        )));
    }
    Ok(canon_parent)
}

/// Block size in bytes for RFC 2104 HMAC-SHA256.
pub const HMAC_SHA256_BLOCK_BYTES: usize = 64;
/// Authentication tag length in bytes for RFC 2104 HMAC-SHA256.
pub const HMAC_SHA256_TAG_BYTES: usize = 32;

/// Computes an RFC 2104 HMAC-SHA256 authentication tag over `msg` using `key`.
#[must_use]
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; HMAC_SHA256_TAG_BYTES] {
    let mut key_block = [0u8; HMAC_SHA256_BLOCK_BYTES];
    if key.len() > HMAC_SHA256_BLOCK_BYTES {
        let hashed = sha256(key);
        key_block[..HMAC_SHA256_TAG_BYTES].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; HMAC_SHA256_BLOCK_BYTES];
    let mut opad = [0x5cu8; HMAC_SHA256_BLOCK_BYTES];
    for (i, &kb) in key_block.iter().enumerate() {
        ipad[i] ^= kb;
        opad[i] ^= kb;
    }

    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(msg);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_digest);
    outer.finalize()
}

/// Verifies an RFC 2104 HMAC-SHA256 tag in constant time.
#[must_use]
pub fn hmac_sha256_verify(
    key: &[u8],
    msg: &[u8],
    expected_tag: &[u8; HMAC_SHA256_TAG_BYTES],
) -> bool {
    let computed = hmac_sha256(key, msg);
    ct_eq_digest(&computed, expected_tag)
}

/// Validates that `candidate` is a safe relative path contained strictly within `sandbox_root`.
///
/// Rejects empty paths, NUL bytes, `..` parent traversal, absolute paths, backslash
/// traversal separators, and any existing symlink component escaping `sandbox_root`.
///
/// # Errors
/// Returns [`OsIoError::PathTraversal`] or [`OsIoError::Io`] on any sandbox violation.
pub fn validate_sandbox_path(sandbox_root: &Path, candidate: &Path) -> Result<PathBuf, OsIoError> {
    let clean_rel = sanitize_relative_path(candidate)?;
    let canon_root = canonical_sandbox_root(sandbox_root)?;
    let comps: Vec<_> = clean_rel.components().collect();
    let mut cur = canon_root.clone();
    for (idx, comp) in comps.iter().enumerate() {
        let Component::Normal(seg) = comp else {
            continue;
        };
        cur.push(seg);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(OsIoError::PathTraversal(format!(
                        "symlink component rejected in `{}`",
                        candidate.display()
                    )));
                }
                let is_last = idx + 1 == comps.len();
                if !is_last && !meta.file_type().is_dir() {
                    return Err(OsIoError::PathTraversal(format!(
                        "non-directory ancestor rejected in `{}`",
                        candidate.display()
                    )));
                }
                let canon_cur = fs::canonicalize(&cur)?;
                if !canon_cur.starts_with(&canon_root) {
                    return Err(OsIoError::PathTraversal(format!(
                        "canonical path `{}` escapes sandbox root",
                        candidate.display()
                    )));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(OsIoError::Io(err)),
        }
    }
    if !cur.starts_with(&canon_root) {
        return Err(OsIoError::PathTraversal(format!(
            "resolved path `{}` escapes sandbox root",
            candidate.display()
        )));
    }
    Ok(cur)
}

fn sanitize_relative_path(path: &Path) -> Result<PathBuf, OsIoError> {
    if path.as_os_str().is_empty() {
        return Err(OsIoError::PathTraversal(String::from(
            "empty path is not permitted",
        )));
    }
    if path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(OsIoError::PathTraversal(String::from(
            "NUL byte in path is not permitted",
        )));
    }

    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                if seg.as_encoded_bytes().contains(&b'\\') {
                    return Err(OsIoError::PathTraversal(format!(
                        "backslash separator rejected in `{}`",
                        path.display()
                    )));
                }
                clean.push(seg);
            }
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
#[path = "os_runtime_p1_tests.rs"]
mod tests_p1;
#[cfg(test)]
#[path = "os_runtime_p2_tests.rs"]
mod tests_p2;
#[cfg(test)]
#[path = "os_runtime_p3_tests.rs"]
mod tests_p3;
#[cfg(test)]
#[path = "os_runtime_p4_tests.rs"]
mod tests_p4;
