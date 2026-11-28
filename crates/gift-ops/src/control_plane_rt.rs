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
    ready: AtomicBool,
    stop_accept: AtomicBool,
    phase: AtomicU8,
    in_flight: AtomicU64,
}

impl ShutdownCoordinator {
    pub const DEFAULT_GRACE_MS: u64 = 25_000;

    pub fn new(grace_period: Duration) -> Self {
        Self {
            grace_period,
            ready: AtomicBool::new(true),
            stop_accept: AtomicBool::new(false),
            phase: AtomicU8::new(ShutdownPhase::Running as u8),
            in_flight: AtomicU64::new(0),
        }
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
        while self.in_flight() > 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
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
}

impl ControlPlaneServer {
    pub fn spawn(
        bind_addr: &str,
        coordinator: Arc<ShutdownCoordinator>,
        metrics: Arc<MetricsRegistry>,
    ) -> OpsResult<Self> {
        let listener = TcpListener::bind(bind_addr).map_err(|source| OpsError::Io {
            context: format!("绑定控制面端口 {bind_addr}"),
            source,
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|source| OpsError::Io {
                context: "设置监听套接字非阻塞".to_string(),
                source,
            })?;
        let local_addr = listener.local_addr().map_err(|source| OpsError::Io {
            context: "读取绑定地址".to_string(),
            source,
        })?;

        let coord_clone = Arc::clone(&coordinator);
        let handle = thread::spawn(move || {
            while !coord_clone.stop_accept.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_http_connection(stream, &coord_clone, &metrics);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            local_addr,
            coordinator,
            handle: Some(handle),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stop(mut self) {
        self.coordinator.stop_accept.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_http_connection(
    mut stream: TcpStream,
    coord: &ShutdownCoordinator,
    metrics: &MetricsRegistry,
) -> OpsResult<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|source| OpsError::Io {
        context: "克隆控制面连接".to_string(),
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
            context: "写回控制面 HTTP 响应".to_string(),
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
        // Connection retry: `ControlPlaneServer::spawn` binds its listener on a background thread
        // and may not be ready immediately when returning; under heavy parallel test load, thread
        // scheduling can stall for seconds. Use bounded backoff (30s cap) to eliminate timing flakes
        // without relaxing any behavioral assertions: exceeding the budget still fails the test.
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut s = loop {
            match TcpStream::connect(addr) {
                Ok(stream) => break stream,
                Err(err) if std::time::Instant::now() < deadline => {
                    let _ = err;
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(err) => panic!("控制面 {addr} 在 30s 预算内未开始监听：{err}"),
            }
        };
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

        server.stop();
    }
}
