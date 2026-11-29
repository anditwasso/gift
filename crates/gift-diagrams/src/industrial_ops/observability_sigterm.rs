//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::render_helpers::{
    escape_json, map_to_node_vec, render_dot, render_mermaid, sanitize_sysml_ident,
};
use super::{IndustrialOpsArtifact, ParsedProject};

// ---------------------------------------------------------------------------
// Artifact 4: Production Observability, W3C TraceContext & SIGTERM Drain
// ---------------------------------------------------------------------------

pub(super) fn build_observability_sigterm_artifact(
    project: &ParsedProject,
) -> IndustrialOpsArtifact {
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    // W3C TraceContext & Telemetry Pipeline Nodes
    nodes.insert(
        "ingress_w3c".to_string(),
        (
            "Ingress Gateway (W3C traceparent / tracestate)".to_string(),
            "ingress".to_string(),
            "obs_ingress".to_string(),
        ),
    );
    nodes.insert(
        "zone_b_runtime".to_string(),
        (
            "Zone B dist_m2 Runtime (CPS Span Propagation)".to_string(),
            "runtime_zone_b".to_string(),
            "obs_zone_b".to_string(),
        ),
    );
    nodes.insert(
        "zone_a_kernel".to_string(),
        (
            "Zone A core_m0 Pure Kernel (Zero-Alloc Deterministic Step)".to_string(),
            "runtime_zone_a".to_string(),
            "obs_zone_a".to_string(),
        ),
    );
    nodes.insert(
        "zone_c_adapter".to_string(),
        (
            "Zone C HostAdapter FFI (Panic-Contained & Taint Guarded)".to_string(),
            "runtime_zone_c".to_string(),
            "obs_zone_c".to_string(),
        ),
    );
    nodes.insert(
        "otel_collector".to_string(),
        (
            "OTLP Collector (Traces + Metrics + Redacted Logs)".to_string(),
            "telemetry".to_string(),
            "obs_otel".to_string(),
        ),
    );

    edges.insert((
        "ingress_w3c".to_string(),
        "zone_b_runtime".to_string(),
        "traceparent_extract".to_string(),
        false,
    ));
    edges.insert((
        "zone_b_runtime".to_string(),
        "zone_a_kernel".to_string(),
        "deterministic_step_span".to_string(),
        false,
    ));
    edges.insert((
        "zone_b_runtime".to_string(),
        "zone_c_adapter".to_string(),
        "traceparent_inject".to_string(),
        false,
    ));
    edges.insert((
        "zone_b_runtime".to_string(),
        "otel_collector".to_string(),
        "otlp_spans_logs".to_string(),
        true,
    ));
    edges.insert((
        "zone_a_kernel".to_string(),
        "otel_collector".to_string(),
        "step_metrics_counters".to_string(),
        true,
    ));
    edges.insert((
        "zone_c_adapter".to_string(),
        "otel_collector".to_string(),
        "ffi_error_spans".to_string(),
        true,
    ));

    // Map discovered designs & effectful functions into observability spans
    let mut span_names: Vec<(String, &str)> = Vec::new();
    for design in &project.designs {
        let did = format!("span_design_{}", sanitize_sysml_ident(&design.name));
        let sname = format!("gift.design.{}", design.name);
        span_names.push((sname, "ZoneA"));
        nodes.insert(
            did.clone(),
            (
                format!("Span: design {}", design.name),
                "design_span".to_string(),
                "obs_span".to_string(),
            ),
        );
        edges.insert((
            "zone_a_kernel".to_string(),
            did.clone(),
            "executes".to_string(),
            false,
        ));
        edges.insert((
            did,
            "otel_collector".to_string(),
            "transition_counter".to_string(),
            true,
        ));
    }

    for func in &project.functions {
        let fid = format!(
            "span_fn_{}_{}",
            sanitize_sysml_ident(&func.module_name),
            sanitize_sysml_ident(&func.name)
        );
        let sname = format!("gift.fn.{}.{}", func.module_name, func.name);
        span_names.push((sname, func.zone));
        let parent_zone = match func.zone {
            "ZoneC" => "zone_c_adapter",
            "ZoneB" => "zone_b_runtime",
            _ => "zone_a_kernel",
        };
        let eff_suffix = if func.effects.is_empty() {
            String::new()
        } else {
            format!(" [{}]", func.effects.join(", "))
        };
        nodes.insert(
            fid.clone(),
            (
                format!("Span: {}::{}{}", func.module_name, func.name, eff_suffix),
                "function_span".to_string(),
                "obs_span".to_string(),
            ),
        );
        edges.insert((
            parent_zone.to_string(),
            fid,
            "instruments".to_string(),
            false,
        ));
    }

    // SIGTERM Graceful-Drain Lifecycle Topology
    let drain_stages = [
        (
            "sigterm_running",
            "RUNNING (Healthy / Ready 200)",
            "drain_state",
        ),
        (
            "sigterm_received",
            "SIGTERM_RECEIVED (Signal Trap)",
            "drain_signal",
        ),
        (
            "sigterm_readiness_503",
            "READINESS_FAIL_503 (Stop New Ingress)",
            "drain_gate",
        ),
        (
            "sigterm_drain_leases",
            "DRAIN_INFLIGHT_LEASES (OneShotLease & CPS)",
            "drain_active",
        ),
        (
            "sigterm_flush_otlp",
            "FLUSH_TELEMETRY_OTLP (ForceFlush Spans)",
            "drain_flush",
        ),
        (
            "sigterm_checkpoint",
            "CHECKPOINT_LEDGER (Fsync Durable State)",
            "drain_checkpoint",
        ),
        ("sigterm_exit_0", "EXIT_0 (Clean Shutdown)", "drain_exit_ok"),
        (
            "sigterm_abort_143",
            "FORCE_ABORT_143 (Drain Deadline Exceeded)",
            "drain_exit_timeout",
        ),
    ];

    for (id, label, cat) in drain_stages {
        nodes.insert(
            id.to_string(),
            (label.to_string(), cat.to_string(), "obs_drain".to_string()),
        );
    }

    edges.insert((
        "sigterm_running".to_string(),
        "sigterm_received".to_string(),
        "SIGTERM / SIGINT".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_received".to_string(),
        "sigterm_readiness_503".to_string(),
        "t=0ms flip_readiness".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_readiness_503".to_string(),
        "ingress_w3c".to_string(),
        "stop_accepting_traffic".to_string(),
        true,
    ));
    edges.insert((
        "sigterm_readiness_503".to_string(),
        "sigterm_drain_leases".to_string(),
        "wait_inflight_zero".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_drain_leases".to_string(),
        "sigterm_flush_otlp".to_string(),
        "all_leases_released".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_flush_otlp".to_string(),
        "otel_collector".to_string(),
        "otlp_force_flush".to_string(),
        true,
    ));
    edges.insert((
        "sigterm_flush_otlp".to_string(),
        "sigterm_checkpoint".to_string(),
        "telemetry_flushed".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_checkpoint".to_string(),
        "sigterm_exit_0".to_string(),
        "ledger_fsynced".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_drain_leases".to_string(),
        "sigterm_abort_143".to_string(),
        "deadline_30s_exceeded".to_string(),
        true,
    ));

    // Secret/PII redaction flag
    let secret_modules: Vec<String> = project
        .modules
        .iter()
        .filter(|m| m.has_secret)
        .map(|m| m.name.clone())
        .collect();

    // Render OpenTelemetry & SIGTERM Graceful-Drain JSON Runbook
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"schema\": \"gift.ops.observability.v1\",");
    let _ = writeln!(
        json,
        "  \"serviceName\": \"{}\",",
        escape_json(&project.manifest.package_name)
    );
    let _ = writeln!(
        json,
        "  \"serviceVersion\": \"{}\",",
        escape_json(&project.manifest.package_version)
    );
    let _ = writeln!(json, "  \"w3cTraceContext\": {{");
    let _ = writeln!(
        json,
        "    \"propagators\": [\"traceparent\", \"tracestate\", \"baggage\"],"
    );
    let _ = writeln!(json, "    \"version\": \"00\",");
    let _ = writeln!(json, "    \"zonePropagation\": {{");
    let _ = writeln!(json, "      \"ZoneA\": \"read_only_correlation_id\",");
    let _ = writeln!(json, "      \"ZoneB\": \"full_cps_span_context\",");
    let _ = writeln!(
        json,
        "      \"ZoneC\": \"explicit_host_adapter_header_injection\""
    );
    let _ = writeln!(json, "    }}");
    let _ = writeln!(json, "  }},");
    let _ = writeln!(json, "  \"piiAndSecretRedaction\": {{");
    let _ = writeln!(
        json,
        "    \"secretsDetectedInSource\": {},",
        if project.all_secrets_present {
            "true"
        } else {
            "false"
        }
    );
    let _ = writeln!(json, "    \"enforced\": true,");
    let _ = write!(json, "    \"redactedModules\": [");
    for (idx, mname) in secret_modules.iter().enumerate() {
        if idx > 0 {
            let _ = write!(json, ", ");
        }
        let _ = write!(json, "\"{}\"", escape_json(mname));
    }
    let _ = writeln!(json, "]");
    let _ = writeln!(json, "  }},");
    let _ = writeln!(json, "  \"telemetrySignals\": {{");
    let _ = writeln!(json, "    \"otlpProtocol\": \"grpc/http2\",");
    let _ = writeln!(json, "    \"metrics\": [");
    let _ = writeln!(json, "      \"gift_design_transitions_total\",");
    let _ = writeln!(json, "      \"gift_zone_a_step_duration_us\",");
    let _ = writeln!(json, "      \"gift_zone_c_ffi_errors_total\",");
    let _ = writeln!(json, "      \"gift_inflight_leases_active\",");
    let _ = writeln!(json, "      \"gift_sigterm_drain_duration_ms\"");
    let _ = writeln!(json, "    ],");
    let _ = writeln!(json, "    \"instrumentedSpans\": [");
    for (idx, (sname, zone)) in span_names.iter().enumerate() {
        let comma = if idx + 1 < span_names.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "      {{ \"span\": \"{}\", \"zone\": \"{zone}\" }}{comma}",
            escape_json(sname)
        );
    }
    let _ = writeln!(json, "    ]");
    let _ = writeln!(json, "  }},");
    let _ = writeln!(json, "  \"sigtermGracefulDrain\": {{");
    let _ = writeln!(json, "    \"signals\": [\"SIGTERM\", \"SIGINT\"],");
    let _ = writeln!(json, "    \"drainDeadlineMs\": 30000,");
    let _ = writeln!(json, "    \"otlpFlushTimeoutMs\": 5000,");
    let _ = writeln!(json, "    \"sequence\": [");
    let _ = writeln!(json, "      \"RUNNING\",");
    let _ = writeln!(json, "      \"SIGTERM_RECEIVED\",");
    let _ = writeln!(json, "      \"READINESS_FAIL_503\",");
    let _ = writeln!(json, "      \"DRAIN_INFLIGHT_LEASES\",");
    let _ = writeln!(json, "      \"FLUSH_TELEMETRY_OTLP\",");
    let _ = writeln!(json, "      \"CHECKPOINT_LEDGER\",");
    let _ = writeln!(json, "      \"EXIT_0\"");
    let _ = writeln!(json, "    ],");
    let _ = writeln!(json, "    \"timeoutFallback\": \"FORCE_ABORT_143\"");
    let _ = writeln!(json, "  }}");
    let _ = writeln!(json, "}}");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("TB", &node_vec, &edge_vec);
    let dot = render_dot("prod_observability_sigterm", "TB", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "prod_observability_sigterm".to_string(),
        title: "Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology".to_string(),
        purpose: "End-to-end production telemetry, W3C TraceContext propagation across Zones A/B/C, Secret/PII redaction, and bounded SIGTERM graceful-drain shutdown topology.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "OpenTelemetry & SIGTERM Graceful-Drain Runbook JSON".to_string(),
        extra_format_ext: "obs.json".to_string(),
        extra_format_body: json,
    }
}
