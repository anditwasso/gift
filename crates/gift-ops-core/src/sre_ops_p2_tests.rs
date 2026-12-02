// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sre_ops` (part 2).

use super::*;

#[test]
fn pitr_scrub_replay_purges_tombstones_sorts_and_computes_merkle_root() {
    let records = ["u3:order-9", "u1:order-1", "u2:order-5", "u2"].map(String::from);
    let tombstones = BTreeSet::from(["u2".to_string()]);
    let (scrubbed, root) = replay_pitr_scrub(&records, &tombstones);
    assert_eq!(
        scrubbed,
        vec!["u1:order-1".to_string(), "u3:order-9".to_string()]
    );
    let res = PitrReplayResult::from_replay(&records, &tombstones);
    assert_eq!(
        (
            res.scrubbed_records,
            res.post_shred_merkle_root,
            res.purged_count
        ),
        (scrubbed, root, 2)
    );
    let (empty, empty_root) = replay_pitr_scrub(&["u2".to_string()], &tombstones);
    assert!(empty.is_empty() && empty_root != root);
}

#[test]
fn chaos_summary_aggregates_outcomes_and_faults() {
    let outcomes = [
        ChaosScenarioOutcome {
            scenario: "disk-full".into(),
            seed: 42,
            injected_faults: 3,
            recovered: true,
        },
        ChaosScenarioOutcome {
            scenario: "net-partition".into(),
            seed: 99,
            injected_faults: 5,
            recovered: false,
        },
    ];
    let s = ChaosSummary::from_outcomes(&outcomes);
    assert_eq!(
        (
            s.total_scenarios,
            s.passed_scenarios,
            s.failed_scenarios,
            s.total_injected_faults,
            s.all_recovered
        ),
        (2, 1, 1, 8, false)
    );
}

#[test]
fn telemetry_export_renders_prometheus_and_otlp_json() {
    let metrics = [TelemetryMetric {
        name: "gift_vm_steps_total".into(),
        help: "Total VM steps executed".into(),
        value: 1024,
        labels: BTreeMap::from([("lane".into(), "reference-vm".into())]),
    }];
    let e = TelemetryExport::from_metrics("gift-ops", &metrics);
    assert!(e.prometheus_text.contains("# HELP gift_vm_steps_total"));
    assert!(
        e.prometheus_text
            .contains("# TYPE gift_vm_steps_total gauge")
    );
    assert!(
        e.prometheus_text
            .contains("gift_vm_steps_total{lane=\"reference-vm\"} 1024")
    );
    assert!(
        e.otlp_json.contains("\"resourceMetrics\"")
            && e.otlp_json.contains("\"stringValue\": \"gift-ops\"")
            && e.otlp_json.contains("\"asInt\": \"1024\"")
    );
}

#[test]
fn calibration_report_computes_p50_p95_p99_ns() {
    assert!(CalibrationReport::from_samples("empty", &[]).is_none());
    let samples: Vec<u64> = (1..=100).rev().collect();
    let r = CalibrationReport::from_samples("verify_step", &samples).unwrap();
    assert_eq!(r.benchmark_name, "verify_step");
    assert_eq!(
        (
            r.sample_count,
            r.min_ns,
            r.p50_ns,
            r.p95_ns,
            r.p99_ns,
            r.max_ns,
            r.mean_ns
        ),
        (100, 1, 50, 95, 99, 100, 50)
    );
}

#[test]
fn telemetry_otlp_and_prometheus_round_trip_preserves_escaping_labels_and_values() {
    let metrics = [
        TelemetryMetric {
            name: "gift_verify_latency_ns".into(),
            help: "Wall 2 verification latency".into(),
            value: 14_250,
            labels: BTreeMap::from([
                ("gate".into(), "g1".into()),
                ("path".into(), "a\\b\"c\nd".into()),
            ]),
        },
        TelemetryMetric {
            name: "gift_active_leases".into(),
            help: "In-flight DMA leases".into(),
            value: 0,
            labels: BTreeMap::new(),
        },
    ];

    let export = TelemetryExport::from_metrics("gift-ops\"svc", &metrics);
    assert_eq!(export.service_name, "gift-ops\"svc");
    assert_eq!(
        export.prometheus_text,
        TelemetryExport::render_prometheus_text(&metrics)
    );
    assert_eq!(
        export.otlp_json,
        TelemetryExport::render_otlp_json("gift-ops\"svc", &metrics)
    );

    // Parse back Prometheus exposition lines and verify round-trip fidelity.
    let mut parsed_prom = Vec::new();
    for line in export.prometheus_text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let (head, val_str) = line.rsplit_once(' ').expect("prom value separator");
        let val: u64 = val_str.parse().expect("valid u64 gauge value");
        if let Some((name, rest)) = head.split_once('{') {
            let inner = rest.strip_suffix('}').expect("closing brace");
            assert!(inner.contains("gate=\"g1\""));
            assert!(inner.contains("path=\"a\\\\b\\\"c\\nd\""));
            parsed_prom.push((name.to_string(), val));
        } else {
            parsed_prom.push((head.to_string(), val));
        }
    }
    assert_eq!(
        parsed_prom,
        vec![
            ("gift_verify_latency_ns".to_string(), 14_250),
            ("gift_active_leases".to_string(), 0),
        ]
    );

    // Verify OTLP JSON escapes service.name, preserves metric ordering, and balances braces/brackets.
    assert!(
        export
            .otlp_json
            .contains("\"stringValue\": \"gift-ops\\\"svc\"")
    );
    assert!(
        export
            .otlp_json
            .contains("\"name\": \"gift_verify_latency_ns\"")
    );
    assert!(export.otlp_json.contains("\"asInt\": \"14250\""));
    assert!(
        export
            .otlp_json
            .contains("\"stringValue\": \"a\\\\b\\\"c\\nd\"")
    );
    assert!(
        export
            .otlp_json
            .contains("\"name\": \"gift_active_leases\"")
    );
    assert!(export.otlp_json.contains("\"asInt\": \"0\""));
    let open_braces = export.otlp_json.matches('{').count();
    let close_braces = export.otlp_json.matches('}').count();
    let open_brackets = export.otlp_json.matches('[').count();
    let close_brackets = export.otlp_json.matches(']').count();
    assert_eq!(open_braces, close_braces);
    assert_eq!(open_brackets, close_brackets);
}
