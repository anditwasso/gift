// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `health_metrics` (Prometheus metric rendering, label escaping, and health probes).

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
