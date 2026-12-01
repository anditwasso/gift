//! Production Day-2 SRE observability and Kubernetes health probes:
//! - Prometheus text exposition format 0.0.4 (`/metrics`) with structured request,
//!   latency histogram, error, fuel, and replay counters.
//! - Kubernetes `/livez` and `/readyz` JSON health probes with fail-closed state
//!   transitions (boot -> ready -> draining -> deadlock watchdog).

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Fixed latency histogram upper bounds in nanoseconds:
/// 100us, 500us, 1ms, 5ms, 25ms, 100ms.
pub const LATENCY_BUCKET_BOUNDS_NS: [u64; 6] = [
    100_000,
    500_000,
    1_000_000,
    5_000_000,
    25_000_000,
    100_000_000,
];

const LATENCY_BUCKET_LABELS_SEC: [&str; 6] = ["0.0001", "0.0005", "0.001", "0.005", "0.025", "0.1"];

/// Cluster PITR/GDPR recovery gate governing `/readyz` fail-closed boot behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryGate {
    /// Restored cluster awaiting `GFSHRED1` tombstone replay.
    PendingShredReplay,
    /// Tombstones replayed; awaiting Merkle ledger verification.
    PendingLedgerVerify,
    /// All recovery gates verified; traffic may be served.
    Open,
}

impl RecoveryGate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PendingShredReplay => "PENDING_SHRED_REPLAY",
            Self::PendingLedgerVerify => "PENDING_LEDGER_VERIFY",
            Self::Open => "OPEN",
        }
    }
}

/// Graceful shutdown phase tracked by the control plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownPhase {
    Running,
    Draining,
    Finalizing,
    Halted,
}

impl ShutdownPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "RUNNING",
            Self::Draining => "DRAINING",
            Self::Finalizing => "FINALIZING",
            Self::Halted => "HALTED",
        }
    }
}

/// Structured SRE counters for latency, errors, fuel budgets, and flight-recorder replay.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SreMetricsRegistry {
    pub requests_total: u64,
    pub errors_total: u64,
    pub errors_by_code: BTreeMap<String, u64>,
    pub fuel_consumed_total: u64,
    pub fuel_exhausted_total: u64,
    pub inflight_requests: u64,
    pub latency_count: u64,
    pub latency_sum_ns: u64,
    pub latency_min_ns: Option<u64>,
    pub latency_max_ns: u64,
    pub latency_bucket_counts: [u64; 6],
    pub replay_frames_verified_total: u64,
    pub replay_frames_rejected_total: u64,
}

impl SreMetricsRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a completed request with its latency in nanoseconds and fuel consumed.
    pub fn record_request(&mut self, latency_ns: u64, fuel_used: u64) {
        self.requests_total = self.requests_total.saturating_add(1);
        self.fuel_consumed_total = self.fuel_consumed_total.saturating_add(fuel_used);
        self.latency_count = self.latency_count.saturating_add(1);
        self.latency_sum_ns = self.latency_sum_ns.saturating_add(latency_ns);
        self.latency_min_ns = Some(
            self.latency_min_ns
                .map_or(latency_ns, |m| m.min(latency_ns)),
        );
        self.latency_max_ns = self.latency_max_ns.max(latency_ns);
        for (idx, &bound) in LATENCY_BUCKET_BOUNDS_NS.iter().enumerate() {
            if latency_ns <= bound {
                self.latency_bucket_counts[idx] = self.latency_bucket_counts[idx].saturating_add(1);
            }
        }
    }

    /// Record an error classified by a bounded-cardinality error code (e.g. `E-FUEL-EXHAUSTED`).
    pub fn record_error(&mut self, code: &str) {
        self.errors_total = self.errors_total.saturating_add(1);
        let entry = self.errors_by_code.entry(code.to_owned()).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    /// Record a fuel budget exhaustion event.
    pub fn record_fuel_exhausted(&mut self, fuel_used: u64) {
        self.fuel_consumed_total = self.fuel_consumed_total.saturating_add(fuel_used);
        self.fuel_exhausted_total = self.fuel_exhausted_total.saturating_add(1);
        self.record_error("E-FUEL-EXHAUSTED");
    }

    /// Set the current in-flight request gauge.
    pub const fn set_inflight(&mut self, inflight: u64) {
        self.inflight_requests = inflight;
    }

    /// Record a verified `GFTREC01` flight-recorder frame.
    pub fn record_replay_verified(&mut self) {
        self.replay_frames_verified_total = self.replay_frames_verified_total.saturating_add(1);
    }

    /// Record a rejected/tampered `GFTREC01` flight-recorder frame.
    pub fn record_replay_rejected(&mut self) {
        self.replay_frames_rejected_total = self.replay_frames_rejected_total.saturating_add(1);
        self.record_error("E-GFTREC01-REJECTED");
    }

    /// Render all counters, gauges, and latency histogram in Prometheus 0.0.4 text exposition format.
    #[must_use]
    pub fn render_prometheus(&self, health: &HealthProbeState) -> String {
        let mut out = String::with_capacity(2048);
        let svc = prom_escape_label(&health.service);
        let ver = prom_escape_label(&health.version);
        let live_val = u8::from(health.is_live());
        let ready_val = u8::from(health.is_ready());

        let _ = writeln!(
            out,
            "# HELP gift_ops_livez Kubernetes liveness probe status (1=live, 0=deadlocked)\n\
             # TYPE gift_ops_livez gauge\n\
             gift_ops_livez{{service=\"{svc}\",version=\"{ver}\"}} {live_val}\n\
             # HELP gift_ops_readyz Kubernetes readiness probe status (1=ready, 0=not_ready)\n\
             # TYPE gift_ops_readyz gauge\n\
             gift_ops_readyz{{service=\"{svc}\",version=\"{ver}\"}} {ready_val}\n\
             # HELP gift_ops_requests_total Total requests processed\n\
             # TYPE gift_ops_requests_total counter\n\
             gift_ops_requests_total{{service=\"{svc}\"}} {}\n\
             # HELP gift_ops_errors_total Total errors observed\n\
             # TYPE gift_ops_errors_total counter\n\
             gift_ops_errors_total{{service=\"{svc}\"}} {}\n\
             # HELP gift_ops_fuel_consumed_total Total deterministic VM fuel consumed\n\
             # TYPE gift_ops_fuel_consumed_total counter\n\
             gift_ops_fuel_consumed_total{{service=\"{svc}\"}} {}\n\
             # HELP gift_ops_fuel_exhausted_total Total requests halted by fuel exhaustion\n\
             # TYPE gift_ops_fuel_exhausted_total counter\n\
             gift_ops_fuel_exhausted_total{{service=\"{svc}\"}} {}\n\
             # HELP gift_ops_inflight_requests Current in-flight requests\n\
             # TYPE gift_ops_inflight_requests gauge\n\
             gift_ops_inflight_requests{{service=\"{svc}\"}} {}\n\
             # HELP gift_ops_replay_frames_verified_total Total GFTREC01 frames verified\n\
             # TYPE gift_ops_replay_frames_verified_total counter\n\
             gift_ops_replay_frames_verified_total{{service=\"{svc}\"}} {}\n\
             # HELP gift_ops_replay_frames_rejected_total Total GFTREC01 frames rejected fail-closed\n\
             # TYPE gift_ops_replay_frames_rejected_total counter\n\
             gift_ops_replay_frames_rejected_total{{service=\"{svc}\"}} {}",
            self.requests_total,
            self.errors_total,
            self.fuel_consumed_total,
            self.fuel_exhausted_total,
            self.inflight_requests,
            self.replay_frames_verified_total,
            self.replay_frames_rejected_total,
        );

        if !self.errors_by_code.is_empty() {
            let _ = writeln!(
                out,
                "# HELP gift_ops_errors_by_code_total Errors partitioned by bounded diagnostic code\n\
                 # TYPE gift_ops_errors_by_code_total counter"
            );
            for (code, count) in &self.errors_by_code {
                let esc = prom_escape_label(code);
                let _ = writeln!(
                    out,
                    "gift_ops_errors_by_code_total{{service=\"{svc}\",code=\"{esc}\"}} {count}"
                );
            }
        }

        let _ = writeln!(
            out,
            "# HELP gift_ops_request_latency_seconds Request latency histogram in seconds\n\
             # TYPE gift_ops_request_latency_seconds histogram"
        );
        for (idx, le) in LATENCY_BUCKET_LABELS_SEC.iter().enumerate() {
            let _ = writeln!(
                out,
                "gift_ops_request_latency_seconds_bucket{{service=\"{svc}\",le=\"{le}\"}} {}",
                self.latency_bucket_counts[idx]
            );
        }
        let sum_sec_whole = self.latency_sum_ns / 1_000_000_000;
        let sum_sec_frac = self.latency_sum_ns % 1_000_000_000;
        let _ = writeln!(
            out,
            "gift_ops_request_latency_seconds_bucket{{service=\"{svc}\",le=\"+Inf\"}} {}\n\
             gift_ops_request_latency_seconds_sum{{service=\"{svc}\"}} {sum_sec_whole}.{sum_sec_frac:09}\n\
             gift_ops_request_latency_seconds_count{{service=\"{svc}\"}} {}",
            self.latency_count, self.latency_count
        );

        out
    }
}

/// Control-plane health state driving `/livez` and `/readyz` HTTP probes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthProbeState {
    pub service: String,
    pub version: String,
    pub watchdog_alive: bool,
    pub config_validated: bool,
    pub schema_compatible: bool,
    pub recovery_gate: RecoveryGate,
    pub shutdown_phase: ShutdownPhase,
}

/// Structured HTTP response for `/livez`, `/readyz`, and `/metrics`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResponse {
    pub http_status: u16,
    pub content_type: &'static str,
    pub body: String,
}

impl HealthProbeState {
    /// Fail-closed initial boot state: live (`200`), not yet ready (`503`).
    #[must_use]
    pub fn new(service: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            version: version.into(),
            watchdog_alive: true,
            config_validated: false,
            schema_compatible: false,
            recovery_gate: RecoveryGate::PendingShredReplay,
            shutdown_phase: ShutdownPhase::Running,
        }
    }

    /// Convenience constructor for a healthy, traffic-ready control plane.
    #[must_use]
    pub fn ready(service: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            version: version.into(),
            watchdog_alive: true,
            config_validated: true,
            schema_compatible: true,
            recovery_gate: RecoveryGate::Open,
            shutdown_phase: ShutdownPhase::Running,
        }
    }

    pub const fn mark_config_validated(&mut self, validated: bool) {
        self.config_validated = validated;
    }

    pub const fn mark_schema_compatible(&mut self, compatible: bool) {
        self.schema_compatible = compatible;
    }

    pub const fn set_recovery_gate(&mut self, gate: RecoveryGate) {
        self.recovery_gate = gate;
    }

    pub const fn set_shutdown_phase(&mut self, phase: ShutdownPhase) {
        self.shutdown_phase = phase;
    }

    /// Transition into graceful drain: `/readyz` returns `503` while `/livez` stays `200`.
    pub const fn begin_drain(&mut self) {
        self.shutdown_phase = ShutdownPhase::Draining;
    }

    /// Trip the worker deadlock watchdog: both `/livez` and `/readyz` return `503`.
    pub const fn trip_watchdog_deadlock(&mut self) {
        self.watchdog_alive = false;
    }

    pub const fn reset_watchdog(&mut self) {
        self.watchdog_alive = true;
    }

    /// `/livez` stays `true` across graceful shutdown phases and only fails on watchdog deadlock.
    #[must_use]
    pub const fn is_live(&self) -> bool {
        self.watchdog_alive
    }

    /// `/readyz` is `true` iff watchdog is alive, config + schema are valid, recovery gate is `OPEN`,
    /// and shutdown phase is `RUNNING`.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.watchdog_alive
            && self.config_validated
            && self.schema_compatible
            && self.recovery_gate == RecoveryGate::Open
            && self.shutdown_phase == ShutdownPhase::Running
    }

    /// Collect all active reasons blocking readiness (empty when ready).
    #[must_use]
    pub fn readiness_blockers(&self) -> Vec<&'static str> {
        let mut reasons = Vec::new();
        if !self.watchdog_alive {
            reasons.push("watchdog_deadlock");
        }
        if !self.config_validated {
            reasons.push("config_unvalidated");
        }
        if !self.schema_compatible {
            reasons.push("schema_incompatible");
        }
        match self.recovery_gate {
            RecoveryGate::PendingShredReplay => reasons.push("recovery_gate_pending_shred_replay"),
            RecoveryGate::PendingLedgerVerify => {
                reasons.push("recovery_gate_pending_ledger_verify")
            }
            RecoveryGate::Open => {}
        }
        match self.shutdown_phase {
            ShutdownPhase::Running => {}
            ShutdownPhase::Draining => reasons.push("shutdown_draining"),
            ShutdownPhase::Finalizing => reasons.push("shutdown_finalizing"),
            ShutdownPhase::Halted => reasons.push("shutdown_halted"),
        }
        reasons
    }

    /// Render the Kubernetes `/livez` JSON probe response.
    #[must_use]
    pub fn livez_response(&self, metrics: &SreMetricsRegistry) -> ProbeResponse {
        let live = self.is_live();
        let status_str = if live { "ok" } else { "fail" };
        let body = format!(
            "{{\n  \"probe\": \"livez\",\n  \"status\": \"{status_str}\",\n  \"service\": {},\n  \"version\": {},\n  \"checks\": {{\n    \"watchdog_alive\": {},\n    \"shutdown_phase\": {}\n  }},\n  \"counters\": {}\n}}\n",
            json_escape(&self.service),
            json_escape(&self.version),
            self.watchdog_alive,
            json_escape(self.shutdown_phase.as_str()),
            render_counters_json(metrics),
        );
        ProbeResponse {
            http_status: if live { 200 } else { 503 },
            content_type: "application/json",
            body,
        }
    }

    /// Render the Kubernetes `/readyz` JSON probe response.
    #[must_use]
    pub fn readyz_response(&self, metrics: &SreMetricsRegistry) -> ProbeResponse {
        let ready = self.is_ready();
        let status_str = if ready { "ok" } else { "not_ready" };
        let blockers = self
            .readiness_blockers()
            .into_iter()
            .map(json_escape)
            .collect::<Vec<_>>()
            .join(", ");
        let body = format!(
            "{{\n  \"probe\": \"readyz\",\n  \"status\": \"{status_str}\",\n  \"service\": {},\n  \"version\": {},\n  \"checks\": {{\n    \"watchdog_alive\": {},\n    \"config_validated\": {},\n    \"schema_compatible\": {},\n    \"recovery_gate\": {},\n    \"shutdown_phase\": {}\n  }},\n  \"blockers\": [{blockers}],\n  \"counters\": {}\n}}\n",
            json_escape(&self.service),
            json_escape(&self.version),
            self.watchdog_alive,
            self.config_validated,
            self.schema_compatible,
            json_escape(self.recovery_gate.as_str()),
            json_escape(self.shutdown_phase.as_str()),
            render_counters_json(metrics),
        );
        ProbeResponse {
            http_status: if ready { 200 } else { 503 },
            content_type: "application/json",
            body,
        }
    }

    /// Render the Prometheus `/metrics` HTTP response.
    #[must_use]
    pub fn metrics_response(&self, metrics: &SreMetricsRegistry) -> ProbeResponse {
        ProbeResponse {
            http_status: 200,
            content_type: "text/plain; version=0.0.4; charset=utf-8",
            body: metrics.render_prometheus(self),
        }
    }

    /// Route an HTTP control-plane probe path (`/livez`, `/readyz`, `/metrics`).
    #[must_use]
    pub fn route_http_probe(&self, path: &str, metrics: &SreMetricsRegistry) -> ProbeResponse {
        match path {
            "/livez" => self.livez_response(metrics),
            "/readyz" => self.readyz_response(metrics),
            "/metrics" => self.metrics_response(metrics),
            other => ProbeResponse {
                http_status: 404,
                content_type: "application/json",
                body: format!(
                    "{{\"error\": \"not_found\", \"path\": {}}}\n",
                    json_escape(other)
                ),
            },
        }
    }
}

fn render_counters_json(m: &SreMetricsRegistry) -> String {
    format!(
        "{{\"requests_total\": {}, \"errors_total\": {}, \"fuel_consumed_total\": {}, \"fuel_exhausted_total\": {}, \"inflight_requests\": {}, \"latency_count\": {}, \"latency_sum_ns\": {}, \"latency_max_ns\": {}}}",
        m.requests_total,
        m.errors_total,
        m.fuel_consumed_total,
        m.fuel_exhausted_total,
        m.inflight_requests,
        m.latency_count,
        m.latency_sum_ns,
        m.latency_max_ns,
    )
}

fn prom_escape_label(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_probe_boot_to_ready_to_drain_to_deadlock_transitions() {
        let metrics = SreMetricsRegistry::new();
        let mut health = HealthProbeState::new("gift-ops", "0.2.0");

        // Fail-closed boot: livez=200, readyz=503
        assert!(health.is_live());
        assert!(!health.is_ready());
        let boot_livez = health.route_http_probe("/livez", &metrics);
        let boot_readyz = health.route_http_probe("/readyz", &metrics);
        assert_eq!(boot_livez.http_status, 200);
        assert_eq!(boot_readyz.http_status, 503);
        assert!(boot_readyz.body.contains("config_unvalidated"));
        assert!(boot_readyz.body.contains("schema_incompatible"));
        assert!(
            boot_readyz
                .body
                .contains("recovery_gate_pending_shred_replay")
        );

        // Advance through config, schema, and PITR recovery gates
        health.mark_config_validated(true);
        health.mark_schema_compatible(true);
        health.set_recovery_gate(RecoveryGate::PendingLedgerVerify);
        assert_eq!(health.readyz_response(&metrics).http_status, 503);
        assert!(
            health
                .readyz_response(&metrics)
                .body
                .contains("recovery_gate_pending_ledger_verify")
        );

        health.set_recovery_gate(RecoveryGate::Open);
        assert!(health.is_ready());
        let open_readyz = health.readyz_response(&metrics);
        assert_eq!(open_readyz.http_status, 200);
        assert!(open_readyz.body.contains("\"status\": \"ok\""));
        assert!(open_readyz.body.contains("\"blockers\": []"));

        // Graceful drain: livez remains 200, readyz becomes 503
        health.begin_drain();
        assert!(health.is_live());
        assert!(!health.is_ready());
        assert_eq!(health.livez_response(&metrics).http_status, 200);
        let drain_readyz = health.readyz_response(&metrics);
        assert_eq!(drain_readyz.http_status, 503);
        assert!(drain_readyz.body.contains("shutdown_draining"));

        // Watchdog deadlock: both livez and readyz return 503
        health.trip_watchdog_deadlock();
        assert!(!health.is_live());
        assert!(!health.is_ready());
        assert_eq!(health.livez_response(&metrics).http_status, 503);
        assert_eq!(health.readyz_response(&metrics).http_status, 503);

        // Unknown route returns 404
        assert_eq!(
            health.route_http_probe("/unknown", &metrics).http_status,
            404
        );
    }

    #[test]
    fn prometheus_exposition_renders_latency_histogram_error_and_fuel_counters() {
        let mut metrics = SreMetricsRegistry::new();
        metrics.record_request(80_000, 120);
        metrics.record_request(1_500_000, 450);
        metrics.record_request(200_000_000, 900);
        metrics.record_fuel_exhausted(10_000);
        metrics.record_replay_verified();
        metrics.record_replay_verified();
        metrics.record_replay_rejected();
        metrics.set_inflight(4);

        let health = HealthProbeState::ready("gift-ops", "0.2.0");
        let resp = health.route_http_probe("/metrics", &metrics);
        assert_eq!(resp.http_status, 200);
        assert_eq!(
            resp.content_type,
            "text/plain; version=0.0.4; charset=utf-8"
        );

        for expected in [
            "# TYPE gift_ops_livez gauge",
            "gift_ops_livez{service=\"gift-ops\",version=\"0.2.0\"} 1",
            "gift_ops_readyz{service=\"gift-ops\",version=\"0.2.0\"} 1",
            "gift_ops_requests_total{service=\"gift-ops\"} 3",
            "gift_ops_errors_total{service=\"gift-ops\"} 2",
            "gift_ops_fuel_consumed_total{service=\"gift-ops\"} 11470",
            "gift_ops_fuel_exhausted_total{service=\"gift-ops\"} 1",
            "gift_ops_inflight_requests{service=\"gift-ops\"} 4",
            "gift_ops_replay_frames_verified_total{service=\"gift-ops\"} 2",
            "gift_ops_replay_frames_rejected_total{service=\"gift-ops\"} 1",
            "gift_ops_errors_by_code_total{service=\"gift-ops\",code=\"E-FUEL-EXHAUSTED\"} 1",
            "gift_ops_errors_by_code_total{service=\"gift-ops\",code=\"E-GFTREC01-REJECTED\"} 1",
            "# TYPE gift_ops_request_latency_seconds histogram",
            "gift_ops_request_latency_seconds_bucket{service=\"gift-ops\",le=\"0.0001\"} 1",
            "gift_ops_request_latency_seconds_bucket{service=\"gift-ops\",le=\"0.005\"} 2",
            "gift_ops_request_latency_seconds_bucket{service=\"gift-ops\",le=\"0.1\"} 2",
            "gift_ops_request_latency_seconds_bucket{service=\"gift-ops\",le=\"+Inf\"} 3",
            "gift_ops_request_latency_seconds_sum{service=\"gift-ops\"} 0.201580000",
            "gift_ops_request_latency_seconds_count{service=\"gift-ops\"} 3",
        ] {
            assert!(
                resp.body.contains(expected),
                "missing `{expected}` in:\n{}",
                resp.body
            );
        }
    }

    #[test]
    fn prometheus_escapes_label_values_safely() {
        let mut metrics = SreMetricsRegistry::new();
        metrics.record_error("E-BAD-\"QUOTE\"\\LINE\n");
        let health = HealthProbeState::ready("svc\"name", "0.2.0");
        let prom = metrics.render_prometheus(&health);
        assert!(prom.contains("service=\"svc\\\"name\""));
        assert!(prom.contains("code=\"E-BAD-\\\"QUOTE\\\"\\\\LINE\\n\""));
    }
}
