// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
use crate::{OpsError, OpsResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 5-stage ordered graceful drain state machine aligned with `ShutdownCoordinator`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShutdownPhase {
    Running = 0,
    IngressFence = 1,
    InFlightDrain = 2,
    CheckpointLeaseRelease = 3,
    OutboxSettle = 4,
    ObserveFlush = 5,
    Terminated = 6,
}

impl ShutdownPhase {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Running,
            1 => Self::IngressFence,
            2 => Self::InFlightDrain,
            3 => Self::CheckpointLeaseRelease,
            4 => Self::OutboxSettle,
            5 => Self::ObserveFlush,
            _ => Self::Terminated,
        }
    }
}

/// Class 2 configurable runtime limits for `gift-ops` control-plane, graceful shutdown,
/// and generated host adapter defaults (aligned with `gift.toml [limits.ops]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpsRuntimeLimits {
    /// Total graceful shutdown drain budget in milliseconds (default: `25_000`).
    pub shutdown_grace_ms: u64,
    /// Kubernetes `preStop` hook sleep duration in seconds (default: `5`).
    pub k8s_pre_stop_secs: u64,
    /// Kubernetes `terminationGracePeriodSeconds` (default: `35`).
    pub k8s_termination_grace_secs: u64,
    /// Kubernetes safety buffer in seconds between drain completion and `SIGKILL` (default: `5`).
    pub k8s_safety_buffer_secs: u64,
    /// Control-plane HTTP socket read timeout in milliseconds (default: `2_000`).
    pub socket_read_timeout_ms: u64,
    /// Polling interval for in-flight drain and non-blocking accept loops in milliseconds (default: `5`).
    pub poll_interval_ms: u64,
    /// Default adapter timeout in milliseconds for `ZoneA` capabilities (default: `0`).
    pub adapter_timeout_zone_a_ms: u64,
    /// Default adapter timeout in milliseconds for `ZoneB` capabilities (default: `1_000`).
    pub adapter_timeout_zone_b_ms: u64,
    /// Default adapter timeout in milliseconds for `ZoneC` DB/CDC capabilities (default: `5_000`).
    pub adapter_timeout_zone_c_db_ms: u64,
    /// Default adapter timeout in milliseconds for `ZoneC` HTTP/Net/AI capabilities (default: `10_000`).
    pub adapter_timeout_zone_c_net_ms: u64,
    /// Default adapter timeout in milliseconds for `ZoneC` Env/Observe capabilities (default: `500`).
    pub adapter_timeout_zone_c_fast_ms: u64,
    /// Default adapter timeout in milliseconds for other `ZoneC` capabilities (default: `3_000`).
    pub adapter_timeout_zone_c_default_ms: u64,
    /// Default max retries for `ZoneA` capabilities (default: `0`).
    pub adapter_max_retries_zone_a: u8,
    /// Default max retries for `ZoneB` capabilities (default: `1`).
    pub adapter_max_retries_zone_b: u8,
    /// Default max retries for `ZoneC` HTTP/Net/DB/CDC capabilities (default: `3`).
    pub adapter_max_retries_zone_c_io: u8,
    /// Default max retries for `ZoneC` AI/Search/Analytics capabilities (default: `2`).
    pub adapter_max_retries_zone_c_query: u8,
    /// Default max retries for other `ZoneC` capabilities (default: `1`).
    pub adapter_max_retries_zone_c_default: u8,
}

impl OpsRuntimeLimits {
    pub const DEFAULT_SHUTDOWN_GRACE_MS: u64 = 25_000;
    pub const DEFAULT_K8S_PRE_STOP_SECS: u64 = 5;
    pub const DEFAULT_K8S_TERMINATION_GRACE_SECS: u64 = 35;
    pub const DEFAULT_K8S_SAFETY_BUFFER_SECS: u64 = 5;
    pub const DEFAULT_SOCKET_READ_TIMEOUT_MS: u64 = 2_000;
    pub const DEFAULT_POLL_INTERVAL_MS: u64 = 5;

    /// Returns the Class 2 default runtime limits.
    pub const fn defaults() -> Self {
        Self {
            shutdown_grace_ms: Self::DEFAULT_SHUTDOWN_GRACE_MS,
            k8s_pre_stop_secs: Self::DEFAULT_K8S_PRE_STOP_SECS,
            k8s_termination_grace_secs: Self::DEFAULT_K8S_TERMINATION_GRACE_SECS,
            k8s_safety_buffer_secs: Self::DEFAULT_K8S_SAFETY_BUFFER_SECS,
            socket_read_timeout_ms: Self::DEFAULT_SOCKET_READ_TIMEOUT_MS,
            poll_interval_ms: Self::DEFAULT_POLL_INTERVAL_MS,
            adapter_timeout_zone_a_ms: 0,
            adapter_timeout_zone_b_ms: 1_000,
            adapter_timeout_zone_c_db_ms: 5_000,
            adapter_timeout_zone_c_net_ms: 10_000,
            adapter_timeout_zone_c_fast_ms: 500,
            adapter_timeout_zone_c_default_ms: 3_000,
            adapter_max_retries_zone_a: 0,
            adapter_max_retries_zone_b: 1,
            adapter_max_retries_zone_c_io: 3,
            adapter_max_retries_zone_c_query: 2,
            adapter_max_retries_zone_c_default: 1,
        }
    }

    /// Class 1 K8s graceful shutdown invariant:
    /// `k8s_termination_grace_secs >= k8s_pre_stop_secs + shutdown_grace_ms.div_ceil(1000) + k8s_safety_buffer_secs`.
    pub fn validate_k8s_grace_budget(&self) -> OpsResult<()> {
        let required_secs = self
            .k8s_pre_stop_secs
            .saturating_add(self.shutdown_grace_ms.div_ceil(1000))
            .saturating_add(self.k8s_safety_buffer_secs);
        if self.k8s_termination_grace_secs < required_secs {
            return Err(OpsError::PolicyViolation(format!(
                "Class 1 K8s graceful shutdown budget violated: k8s_termination_grace_secs ({}) < k8s_pre_stop_secs ({}) + shutdown_grace_ms.div_ceil(1000) ({}) + k8s_safety_buffer_secs ({}) = {}",
                self.k8s_termination_grace_secs,
                self.k8s_pre_stop_secs,
                self.shutdown_grace_ms.div_ceil(1000),
                self.k8s_safety_buffer_secs,
                required_secs,
            )));
        }
        Ok(())
    }

    pub const fn shutdown_grace_duration(&self) -> Duration {
        Duration::from_millis(self.shutdown_grace_ms)
    }

    pub const fn socket_read_timeout(&self) -> Duration {
        Duration::from_millis(self.socket_read_timeout_ms)
    }

    pub const fn poll_interval(&self) -> Duration {
        let ms = if self.poll_interval_ms == 0 {
            1
        } else {
            self.poll_interval_ms
        };
        Duration::from_millis(ms)
    }
}

impl Default for OpsRuntimeLimits {
    fn default() -> Self {
        Self::defaults()
    }
}

/// OTLP/JSON-compatible span status code.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OtlpStatusCode {
    Unset = 0,
    Ok = 1,
    Error = 2,
}

/// OTLP/JSON-compatible span structure (`BTreeMap` ensures deterministic attribute ordering).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OtlpSpan {
    pub trace_id: String,
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start_time_unix_nano: u128,
    pub end_time_unix_nano: u128,
    pub status: OtlpStatusCode,
    pub attributes: BTreeMap<String, String>,
}

/// OTLP batch export payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OtlpTraceBatch {
    pub service_name: String,
    pub service_version: String,
    pub spans: Vec<OtlpSpan>,
}

/// Thread-safe OTLP span buffer.
#[derive(Debug)]
pub struct SpanRecorder {
    service_name: String,
    service_version: String,
    spans: Mutex<Vec<OtlpSpan>>,
}

impl SpanRecorder {
    pub fn new(service_name: impl Into<String>, service_version: impl Into<String>) -> Self {
        Self {
            service_name: service_name.into(),
            service_version: service_version.into(),
            spans: Mutex::new(Vec::new()),
        }
    }

    pub fn record(&self, span: OtlpSpan) {
        if let Ok(mut guard) = self.spans.lock() {
            guard.push(span);
        }
    }

    pub fn now_unix_nano() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    }

    pub fn drain_batch(&self) -> OtlpTraceBatch {
        let drained = match self.spans.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => Vec::new(),
        };
        OtlpTraceBatch {
            service_name: self.service_name.clone(),
            service_version: self.service_version.clone(),
            spans: drained,
        }
    }
}

/// Prometheus text exposition format (0.0.4) metrics registry.
#[derive(Debug, Default)]
pub struct MetricsRegistry {
    pub http_requests_total: AtomicU64,
    pub atomic_publishes_total: AtomicU64,
    pub worktree_settlements_total: AtomicU64,
    pub pitr_tombstones_replayed_total: AtomicU64,
}

impl MetricsRegistry {
    /// Renders deterministic metrics text conforming to Prometheus text exposition format 0.0.4.
    pub fn render_prometheus(&self, coord: &ShutdownCoordinator) -> String {
        let mut metrics: BTreeMap<&'static str, (&'static str, &'static str, u64)> =
            BTreeMap::new();
        metrics.insert(
            "gift_ops_atomic_publishes_total",
            (
                "Total atomic filesystem publish batches completed",
                "counter",
                self.atomic_publishes_total.load(Ordering::Relaxed),
            ),
        );
        metrics.insert(
            "gift_ops_http_requests_total",
            (
                "Total control-plane HTTP probe/metrics requests served",
                "counter",
                self.http_requests_total.load(Ordering::Relaxed),
            ),
        );
        metrics.insert(
            "gift_ops_in_flight_requests",
            (
                "Current in-flight operations tracked by shutdown coordinator",
                "gauge",
                coord.in_flight(),
            ),
        );
        metrics.insert(
            "gift_ops_pitr_tombstones_replayed_total",
            (
                "Total GDPR shred tombstones replayed during PITR restores",
                "counter",
                self.pitr_tombstones_replayed_total.load(Ordering::Relaxed),
            ),
        );
        metrics.insert(
            "gift_ops_ready",
            (
                "Control-plane readiness state (1=ready, 0=draining/unready)",
                "gauge",
                u64::from(coord.is_ready()),
            ),
        );
        metrics.insert(
            "gift_ops_shutdown_phase",
            (
                "Current graceful shutdown coordinator phase (0=Running..6=Terminated)",
                "gauge",
                coord.phase() as u64,
            ),
        );
        metrics.insert(
            "gift_ops_worktree_settlements_total",
            (
                "Total Git worktree atomic settlements completed",
                "counter",
                self.worktree_settlements_total.load(Ordering::Relaxed),
            ),
        );

        let mut out = String::new();
        for (name, (help, kind, val)) in metrics {
            out.push_str(&format!("# HELP {name} {help}\n"));
            out.push_str(&format!("# TYPE {name} {kind}\n"));
            out.push_str(&format!("{name} {val}\n"));
        }
        out
    }
}

/// Execution report for graceful drain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrainReport {
    pub clean: bool,
    /// Returns `0` on clean drain, or `124` if the grace period expires.
    pub exit_code: i32,
    pub remaining_in_flight: u64,
    pub flushed_spans: usize,
}

/// Graceful `SIGTERM` drain coordinator (5-stage budget: 0% / 40% / 30% / 20% / 10%).
#[derive(Debug)]
pub struct ShutdownCoordinator {
    grace_period: Duration,
    limits: OpsRuntimeLimits,
    ready: AtomicBool,
    stop_accept: AtomicBool,
    phase: AtomicU8,
    in_flight: AtomicU64,
}

impl ShutdownCoordinator {
    pub const DEFAULT_GRACE_MS: u64 = OpsRuntimeLimits::DEFAULT_SHUTDOWN_GRACE_MS;

    pub fn new(grace_period: Duration) -> Self {
        let mut limits = OpsRuntimeLimits::defaults();
        let grace_ms = u64::try_from(grace_period.as_millis()).unwrap_or(u64::MAX);
        limits.shutdown_grace_ms = grace_ms;
        limits.k8s_termination_grace_secs = limits
            .k8s_pre_stop_secs
            .saturating_add(grace_ms.div_ceil(1000))
            .saturating_add(limits.k8s_safety_buffer_secs);
        Self {
            grace_period,
            limits,
            ready: AtomicBool::new(true),
            stop_accept: AtomicBool::new(false),
            phase: AtomicU8::new(ShutdownPhase::Running as u8),
            in_flight: AtomicU64::new(0),
        }
    }

    /// Constructs a `ShutdownCoordinator` from [`OpsRuntimeLimits`] after enforcing
    /// the Class 1 K8s graceful shutdown invariant.
    pub fn from_limits(limits: OpsRuntimeLimits) -> OpsResult<Self> {
        limits.validate_k8s_grace_budget()?;
        Ok(Self {
            grace_period: limits.shutdown_grace_duration(),
            limits,
            ready: AtomicBool::new(true),
            stop_accept: AtomicBool::new(false),
            phase: AtomicU8::new(ShutdownPhase::Running as u8),
            in_flight: AtomicU64::new(0),
        })
    }

    pub const fn limits(&self) -> OpsRuntimeLimits {
        self.limits
    }

    /// `/livez` remains alive even during drain until process exit.
    pub fn is_live(&self) -> bool {
        self.phase() != ShutdownPhase::Terminated
    }

    /// `/readyz` flips to `false` (HTTP 503) immediately when `SIGTERM` triggers stage 1.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn phase(&self) -> ShutdownPhase {
        ShutdownPhase::from_u8(self.phase.load(Ordering::Acquire))
    }

    pub fn in_flight(&self) -> u64 {
        self.in_flight.load(Ordering::Acquire)
    }

    pub fn enter_in_flight(&self) {
        self.in_flight.fetch_add(1, Ordering::AcqRel);
    }

    pub fn leave_in_flight(&self) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
    }

    /// Triggers stage 1 (Ingress Fence), immediately setting `/readyz` to `503`.
    pub fn trigger_sigterm(&self) {
        self.ready.store(false, Ordering::Release);
        self.phase
            .store(ShutdownPhase::IngressFence as u8, Ordering::Release);
    }

    /// Runs the 5-stage ordered drain and flushes buffered OTLP spans in stage 5.
    pub fn execute_ordered_drain<F1, F2, F3>(
        &self,
        recorder: &SpanRecorder,
        mut checkpoint_leases: F1,
        mut settle_outbox: F2,
        mut flush_telemetry: F3,
    ) -> DrainReport
    where
        F1: FnMut(),
        F2: FnMut(),
        F3: FnMut(OtlpTraceBatch),
    {
        self.trigger_sigterm();

        let total_ms = self.grace_period.as_millis().max(10) as u64;
        let in_flight_budget = Duration::from_millis((total_ms * 40) / 100);

        // Stage 2: wait for in-flight requests/transactions to drain (40% budget).
        self.phase
            .store(ShutdownPhase::InFlightDrain as u8, Ordering::Release);
        let deadline = Instant::now() + in_flight_budget;
        let poll_interval = self.limits.poll_interval();
        while self.in_flight() > 0 && Instant::now() < deadline {
            thread::sleep(poll_interval);
        }

        // Stage 3: persist `PersistedCps` checkpoints and release leases (30% budget).
        self.phase.store(
            ShutdownPhase::CheckpointLeaseRelease as u8,
            Ordering::Release,
        );
        checkpoint_leases();

        // Stage 4: settle in-flight outbox items (20% budget; never reset timed-out DISPATCHING).
        self.phase
            .store(ShutdownPhase::OutboxSettle as u8, Ordering::Release);
        settle_outbox();

        // Stage 5: flush telemetry and close listeners (10% budget).
        self.phase
            .store(ShutdownPhase::ObserveFlush as u8, Ordering::Release);
        let batch = recorder.drain_batch();
        let flushed_spans = batch.spans.len();
        flush_telemetry(batch);

        self.stop_accept.store(true, Ordering::Release);
        self.phase
            .store(ShutdownPhase::Terminated as u8, Ordering::Release);

        let remaining = self.in_flight();
        let clean = remaining == 0;
        DrainReport {
            clean,
            exit_code: if clean { 0 } else { 124 },
            remaining_in_flight: remaining,
            flushed_spans,
        }
    }
}

/// Standard-library-only control-plane HTTP server exposing `/livez`, `/readyz`, and `/metrics`.
pub struct ControlPlaneServer {
    local_addr: SocketAddr,
    coordinator: Arc<ShutdownCoordinator>,
    handle: Option<JoinHandle<()>>,
    accept_failure: Arc<Mutex<Option<String>>>,
}

impl ControlPlaneServer {
    pub fn spawn(
        bind_addr: &str,
        coordinator: Arc<ShutdownCoordinator>,
        metrics: Arc<MetricsRegistry>,
    ) -> OpsResult<Self> {
        let limits = coordinator.limits();
        Self::spawn_with_limits(bind_addr, coordinator, metrics, limits)
    }

    pub fn spawn_with_limits(
        bind_addr: &str,
        coordinator: Arc<ShutdownCoordinator>,
        metrics: Arc<MetricsRegistry>,
        limits: OpsRuntimeLimits,
    ) -> OpsResult<Self> {
        limits.validate_k8s_grace_budget()?;
        let listener = TcpListener::bind(bind_addr).map_err(|source| OpsError::Io {
            context: format!("bind control-plane port {bind_addr}"),
            source,
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|source| OpsError::Io {
                context: "set listening socket non-blocking".to_string(),
                source,
            })?;
        let local_addr = listener.local_addr().map_err(|source| OpsError::Io {
            context: "read bound socket address".to_string(),
            source,
        })?;

        let read_timeout = limits.socket_read_timeout();
        let poll_interval = limits.poll_interval();
        let coord_clone = Arc::clone(&coordinator);
        let accept_failure = Arc::new(Mutex::new(None::<String>));
        let failure_slot = Arc::clone(&accept_failure);
        let handle = thread::spawn(move || {
            while !coord_clone.stop_accept.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ =
                            handle_http_connection(stream, &coord_clone, &metrics, read_timeout);
                    }
                    // A peer that aborts before `accept` completes is routine under concurrent
                    // client load; the listener stays open and the next iteration serves the
                    // remaining backlog. Only a non-transient accept error ends the loop.
                    Err(err) if is_transient_accept_error(&err) => {
                        thread::sleep(poll_interval);
                    }
                    Err(err) => {
                        if let Ok(mut slot) = failure_slot.lock() {
                            *slot = Some(format!("control-plane accept loop aborted: {err}"));
                        }
                        break;
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            coordinator,
            handle: Some(handle),
            accept_failure,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stop(mut self) -> OpsResult<()> {
        self.coordinator.stop_accept.store(true, Ordering::Release);
        let mut panic_payload = None;
        if let Some(h) = self.handle.take()
            && let Err(payload) = h.join()
        {
            panic_payload = Some(
                payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_else(|| "non-string panic payload".to_string()),
            );
        }
        let failure = self
            .accept_failure
            .lock()
            .ok()
            .and_then(|slot| slot.clone());
        match (panic_payload, failure) {
            (None, None) => Ok(()),
            (Some(panic), None) => Err(OpsError::Io {
                context: format!("control-plane accept thread panicked: {panic}"),
                source: std::io::Error::other("accept thread panic"),
            }),
            (_, Some(failure)) => Err(OpsError::Io {
                context: failure,
                source: std::io::Error::other("accept loop aborted"),
            }),
        }
    }
}

/// Errors that a non-blocking listener may return while the service stays healthy.
fn is_transient_accept_error(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::WouldBlock
            | std::io::ErrorKind::Interrupted
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::TimedOut
    )
}

fn handle_http_connection(
    mut stream: TcpStream,
    coord: &ShutdownCoordinator,
    metrics: &MetricsRegistry,
    read_timeout: Duration,
) -> OpsResult<()> {
    let _ = stream.set_read_timeout(Some(read_timeout));
    let mut reader = BufReader::new(stream.try_clone().map_err(|source| OpsError::Io {
        context: "clone control-plane connection".to_string(),
        source,
    })?);
    let mut request_line = String::new();
    let _ = reader.read_line(&mut request_line);
    metrics.http_requests_total.fetch_add(1, Ordering::Relaxed);

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let (status, content_type, body) = match (method, path) {
        ("GET", "/livez") => {
            if coord.is_live() {
                ("200 OK", "text/plain; charset=utf-8", "ok\n".to_string())
            } else {
                (
                    "503 Service Unavailable",
                    "text/plain; charset=utf-8",
                    "terminated\n".to_string(),
                )
            }
        }
        ("GET", "/readyz") => {
            if coord.is_ready() {
                ("200 OK", "text/plain; charset=utf-8", "ready\n".to_string())
            } else {
                (
                    "503 Service Unavailable",
                    "text/plain; charset=utf-8",
                    "draining\n".to_string(),
                )
            }
        }
        ("GET", "/metrics") => (
            "200 OK",
            "text/plain; version=0.0.4; charset=utf-8",
            metrics.render_prometheus(coord),
        ),
        ("GET", _) => (
            "404 Not Found",
            "text/plain; charset=utf-8",
            "not found\n".to_string(),
        ),
        _ => (
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            "method not allowed\n".to_string(),
        ),
    };

    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|source| OpsError::Io {
            context: "write control-plane HTTP response".to_string(),
            source,
        })?;
    let _ = stream.flush();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn http_get(addr: SocketAddr, path: &str) -> String {
        // `ControlPlaneServer::spawn_with_limits` binds the listener synchronously before it
        // returns, so a connect that fails here is a real defect, not a readiness race: the
        // accept loop has either died or the socket was closed. Fail immediately and keep the
        // OS error kind in the message instead of masking it behind a retry budget.
        let mut s = TcpStream::connect(addr)
            .unwrap_or_else(|err| panic!("control plane {addr} is not connectable: {err}"));
        s.set_read_timeout(Some(Duration::from_secs(10)))
            .expect("read timeout");
        let req = format!(
            "GET {path} HTTP/1.1
Host: localhost
Connection: close

"
        );
        s.write_all(req.as_bytes()).expect("write");
        // Chunked read: the server closes with `Connection: close`, which under high concurrency
        // can surface as `ConnectionReset` before the kernel buffer drains. Treat peer-reset as
        // EOF while still propagating all other errors; callers assert the full status line and body.
        let mut resp = String::new();
        let mut buf = [0u8; 4096];
        loop {
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => resp.push_str(&String::from_utf8_lossy(&buf[..n])),
                Err(err)
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::ConnectionReset
                            | std::io::ErrorKind::ConnectionAborted
                            | std::io::ErrorKind::UnexpectedEof
                    ) =>
                {
                    break;
                }
                Err(err) => panic!("read: {err}"),
            }
        }
        resp
    }

    #[test]
    fn probes_metrics_and_five_phase_graceful_drain() {
        let coord = Arc::new(ShutdownCoordinator::new(Duration::from_millis(200)));
        let metrics = Arc::new(MetricsRegistry::default());
        let recorder = SpanRecorder::new("gift-ops", "0.1.0");

        let server =
            ControlPlaneServer::spawn("127.0.0.1:0", Arc::clone(&coord), Arc::clone(&metrics))
                .expect("spawn");
        let addr = server.local_addr();

        assert!(http_get(addr, "/livez").starts_with("HTTP/1.1 200 OK"));
        assert!(http_get(addr, "/readyz").starts_with("HTTP/1.1 200 OK"));

        let prom = http_get(addr, "/metrics");
        assert!(prom.contains("# TYPE gift_ops_ready gauge"));
        assert!(prom.contains("gift_ops_ready 1"));

        // Trigger SIGTERM stage 1: `/readyz` immediately returns 503 while `/livez` stays 200.
        coord.trigger_sigterm();
        assert!(http_get(addr, "/readyz").starts_with("HTTP/1.1 503 Service Unavailable"));
        assert!(http_get(addr, "/livez").starts_with("HTTP/1.1 200 OK"));

        // Record an OTLP span and run the full 5-stage drain.
        let now = SpanRecorder::now_unix_nano();
        recorder.record(OtlpSpan {
            trace_id: "0123456789abcdef0123456789abcdef".to_string(),
            span_id: "0123456789abcdef".to_string(),
            parent_span_id: None,
            name: "gift.ops.settle".to_string(),
            start_time_unix_nano: now,
            end_time_unix_nano: now + 1_000,
            status: OtlpStatusCode::Ok,
            attributes: BTreeMap::from([("component".to_string(), "gift-ops".to_string())]),
        });

        let mut exported = 0usize;
        let report = coord.execute_ordered_drain(
            &recorder,
            || {},
            || {},
            |batch| {
                exported = batch.spans.len();
            },
        );
        assert!(report.clean);
        assert_eq!(report.exit_code, 0);
        assert_eq!(report.flushed_spans, 1);
        assert_eq!(exported, 1);

        server
            .stop()
            .expect("accept thread must terminate without error");
    }

    #[test]
    fn ops_runtime_limits_enforces_class1_k8s_grace_budget() {
        let defaults = OpsRuntimeLimits::default();
        assert!(defaults.validate_k8s_grace_budget().is_ok());
        assert_eq!(defaults.shutdown_grace_ms, 25_000);
        assert_eq!(defaults.socket_read_timeout_ms, 2_000);

        // Fractional second rounds up via div_ceil(1000): 5 + ceil(25_001/1000)=26 + 5 = 36 > 35.
        let mut violated = defaults;
        violated.shutdown_grace_ms = 25_001;
        violated.k8s_termination_grace_secs = 35;
        assert!(violated.validate_k8s_grace_budget().is_err());
        assert!(ShutdownCoordinator::from_limits(violated).is_err());

        // Exact boundary 36 passes.
        violated.k8s_termination_grace_secs = 36;
        assert!(violated.validate_k8s_grace_budget().is_ok());
        let coord = ShutdownCoordinator::from_limits(violated).expect("valid K8s grace budget");
        assert_eq!(coord.limits(), violated);
    }
}
