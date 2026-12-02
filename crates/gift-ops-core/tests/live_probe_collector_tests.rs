#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Live TCP loopback integration tests for `gift_ops_core::health_metrics`
//! (`/livez`, `/readyz`, `/metrics`) and `gift_ops_core::sre_ops` OTLP JSON export.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gift_ops_core::health_metrics::{HealthProbeState, RecoveryGate, SreMetricsRegistry};
use gift_ops_core::sre_ops::{TelemetryExport, TelemetryMetric};

#[derive(Debug)]
struct HttpResponse {
    status_code: u16,
    headers: BTreeMap<String, String>,
    body: String,
}

#[derive(Debug)]
struct CapturedOtlpRequest {
    request_line: String,
    content_type: String,
    body: String,
}

const fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

fn send_http_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: &str,
) -> HttpResponse {
    let mut stream = TcpStream::connect(addr).expect("connect to loopback server");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("set write timeout");

    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(ct) = content_type {
        let _ = write!(request, "Content-Type: {ct}\r\n");
    }
    if !body.is_empty() {
        let _ = write!(request, "Content-Length: {}\r\n", body.len());
    }
    request.push_str("\r\n");
    request.push_str(body);

    stream
        .write_all(request.as_bytes())
        .expect("write HTTP request");
    stream.flush().expect("flush HTTP request");

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .expect("read complete HTTP response");
    let text = String::from_utf8(raw).expect("response must be valid UTF-8");
    let (head, resp_body) = text
        .split_once("\r\n\r\n")
        .expect("response must contain header/body CRLF separator");

    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("HTTP status line");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .expect("HTTP status code token")
        .parse::<u16>()
        .expect("numeric HTTP status code");

    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    HttpResponse {
        status_code,
        headers,
        body: resp_body.to_owned(),
    }
}

fn read_request_head<R: BufRead>(reader: &mut R) -> (String, BTreeMap<String, String>) {
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .expect("read HTTP request line");
    let request_line = request_line.trim_end_matches(['\r', '\n']).to_owned();

    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).expect("read HTTP header line");
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    (request_line, headers)
}

fn spawn_probe_server(
    state: Arc<Mutex<(HealthProbeState, SreMetricsRegistry)>>,
    expected_requests: usize,
) -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback probe listener");
    let addr = listener.local_addr().expect("probe listener local_addr");

    let handle = thread::spawn(move || {
        for _ in 0..expected_requests {
            let (mut stream, _peer) = listener.accept().expect("accept probe client");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set server read timeout");
            stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .expect("set server write timeout");

            let path = {
                let mut reader = BufReader::new(&stream);
                let (req_line, _headers) = read_request_head(&mut reader);
                req_line
                    .split_whitespace()
                    .nth(1)
                    .expect("HTTP request target path")
                    .to_owned()
            };

            let probe = {
                let guard = state.lock().expect("lock shared probe state");
                guard.0.route_http_probe(&path, &guard.1)
            };

            let status = probe.http_status;
            let reason = reason_phrase(status);
            let wire = format!(
                "HTTP/1.1 {status} {reason}\r\n\
                 Content-Type: {}\r\n\
                 Content-Length: {}\r\n\
                 Connection: close\r\n\
                 \r\n\
                 {}",
                probe.content_type,
                probe.body.len(),
                probe.body,
            );
            stream
                .write_all(wire.as_bytes())
                .expect("write probe HTTP response");
            stream.flush().expect("flush probe HTTP response");
        }
    });

    (addr, handle)
}

fn spawn_otlp_collector(
    expected_exports: usize,
) -> (SocketAddr, thread::JoinHandle<Vec<CapturedOtlpRequest>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback OTLP collector");
    let addr = listener.local_addr().expect("collector local_addr");

    let handle = thread::spawn(move || {
        let mut captured = Vec::with_capacity(expected_exports);
        for _ in 0..expected_exports {
            let (mut stream, _peer) = listener.accept().expect("accept OTLP exporter");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set collector read timeout");
            stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .expect("set collector write timeout");

            let (request_line, content_type, body) = {
                let mut reader = BufReader::new(&stream);
                let (req_line, headers) = read_request_head(&mut reader);
                let content_len = headers
                    .get("content-length")
                    .expect("OTLP POST must include Content-Length")
                    .parse::<usize>()
                    .expect("numeric Content-Length");
                let mut payload = vec![0u8; content_len];
                reader
                    .read_exact(&mut payload)
                    .expect("read exact OTLP JSON payload");
                let body = String::from_utf8(payload).expect("OTLP payload must be UTF-8");
                let ct = headers.get("content-type").cloned().unwrap_or_default();
                (req_line, ct, body)
            };

            captured.push(CapturedOtlpRequest {
                request_line,
                content_type,
                body,
            });

            let ack = r#"{"partialSuccess":{}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\n\
                 Content-Type: application/json\r\n\
                 Content-Length: {}\r\n\
                 Connection: close\r\n\
                 \r\n\
                 {ack}",
                ack.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write OTLP collector response");
            stream.flush().expect("flush OTLP collector response");
        }
        captured
    });

    (addr, handle)
}

#[test]
fn live_tcp_probe_server_lifecycle_boot_ready_drain_and_metrics() {
    let shared = Arc::new(Mutex::new((
        HealthProbeState::new("gift-ops-node", "0.2.0"),
        SreMetricsRegistry::new(),
    )));

    // Total requests exercised across Boot (2), Ready (2), Drain (2), and unknown path (1).
    let (addr, server) = spawn_probe_server(Arc::clone(&shared), 7);

    // 1. Boot phase: /livez returns 200 OK; /readyz fails closed with 503.
    let boot_livez = send_http_request(addr, "GET", "/livez", None, "");
    assert_eq!(boot_livez.status_code, 200);
    assert_eq!(
        boot_livez.headers.get("content-type").map(String::as_str),
        Some("application/json")
    );
    assert!(boot_livez.body.contains(r#""probe": "livez""#));
    assert!(boot_livez.body.contains(r#""status": "ok""#));

    let boot_readyz = send_http_request(addr, "GET", "/readyz", None, "");
    assert_eq!(boot_readyz.status_code, 503);
    assert_eq!(
        boot_readyz.headers.get("content-type").map(String::as_str),
        Some("application/json")
    );
    assert!(boot_readyz.body.contains(r#""probe": "readyz""#));
    assert!(boot_readyz.body.contains(r#""status": "not_ready""#));
    assert!(boot_readyz.body.contains("config_unvalidated"));
    assert!(boot_readyz.body.contains("schema_incompatible"));
    assert!(
        boot_readyz
            .body
            .contains("recovery_gate_pending_shred_replay")
    );

    // 2. Transition to Ready and record real latency, fuel, error, and replay metrics.
    {
        let mut guard = shared.lock().expect("lock state for ready transition");
        let (health, metrics) = &mut *guard;
        health.mark_config_validated(true);
        health.mark_schema_compatible(true);
        health.set_recovery_gate(RecoveryGate::Open);

        metrics.record_request(80_000, 120);
        metrics.record_request(750_000, 340);
        metrics.record_request(12_000_000, 540);
        metrics.record_fuel_exhausted(500);
        metrics.record_error("E-NET-TIMEOUT");
        metrics.set_inflight(4);
        metrics.record_replay_verified();
    }

    let ready_resp = send_http_request(addr, "GET", "/readyz", None, "");
    assert_eq!(ready_resp.status_code, 200);
    assert!(ready_resp.body.contains(r#""status": "ok""#));
    assert!(ready_resp.body.contains(r#""blockers": []"#));

    let metrics_resp = send_http_request(addr, "GET", "/metrics", None, "");
    assert_eq!(metrics_resp.status_code, 200);
    assert_eq!(
        metrics_resp.headers.get("content-type").map(String::as_str),
        Some("text/plain; version=0.0.4; charset=utf-8")
    );
    let prom = &metrics_resp.body;
    assert!(prom.contains("# TYPE gift_ops_requests_total counter"));
    assert!(prom.contains(r#"gift_ops_livez{service="gift-ops-node",version="0.2.0"} 1"#));
    assert!(prom.contains(r#"gift_ops_readyz{service="gift-ops-node",version="0.2.0"} 1"#));
    assert!(prom.contains(r#"gift_ops_requests_total{service="gift-ops-node"} 3"#));
    assert!(prom.contains(r#"gift_ops_errors_total{service="gift-ops-node"} 2"#));
    assert!(prom.contains(r#"gift_ops_fuel_consumed_total{service="gift-ops-node"} 1500"#));
    assert!(prom.contains(r#"gift_ops_fuel_exhausted_total{service="gift-ops-node"} 1"#));
    assert!(prom.contains(r#"gift_ops_inflight_requests{service="gift-ops-node"} 4"#));
    assert!(prom.contains(r#"gift_ops_replay_frames_verified_total{service="gift-ops-node"} 1"#));
    assert!(prom.contains(
        r#"gift_ops_errors_by_code_total{service="gift-ops-node",code="E-FUEL-EXHAUSTED"} 1"#
    ));
    assert!(prom.contains(
        r#"gift_ops_errors_by_code_total{service="gift-ops-node",code="E-NET-TIMEOUT"} 1"#
    ));
    assert!(prom.contains("# TYPE gift_ops_request_latency_seconds histogram"));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="0.0001"} 1"#
    ));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="0.0005"} 1"#
    ));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="0.001"} 2"#
    ));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="0.005"} 2"#
    ));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="0.025"} 3"#
    ));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="0.1"} 3"#
    ));
    assert!(prom.contains(
        r#"gift_ops_request_latency_seconds_bucket{service="gift-ops-node",le="+Inf"} 3"#
    ));
    assert!(
        prom.contains(
            r#"gift_ops_request_latency_seconds_sum{service="gift-ops-node"} 0.012830000"#
        )
    );
    assert!(prom.contains(r#"gift_ops_request_latency_seconds_count{service="gift-ops-node"} 3"#));

    // 3. Drain phase: /readyz fails closed with 503 while /livez remains 200.
    {
        let mut guard = shared.lock().expect("lock state for drain transition");
        guard.0.begin_drain();
    }

    let drain_readyz = send_http_request(addr, "GET", "/readyz", None, "");
    assert_eq!(drain_readyz.status_code, 503);
    assert!(drain_readyz.body.contains(r#""status": "not_ready""#));
    assert!(drain_readyz.body.contains("shutdown_draining"));

    let drain_livez = send_http_request(addr, "GET", "/livez", None, "");
    assert_eq!(drain_livez.status_code, 200);
    assert!(drain_livez.body.contains(r#""shutdown_phase": "DRAINING""#));

    // 4. Unknown route returns 404 fail-closed JSON.
    let missing = send_http_request(addr, "GET", "/unknown", None, "");
    assert_eq!(missing.status_code, 404);
    assert!(missing.body.contains(r#""error": "not_found""#));

    server.join().expect("probe server thread join");
}

#[test]
fn live_tcp_otlp_json_export_round_trip_is_deterministic() {
    let metrics = [
        TelemetryMetric {
            name: String::from("gift_vm_fuel_consumed"),
            help: String::from("Total deterministic VM fuel consumed"),
            value: 42_000,
            labels: BTreeMap::from([
                (String::from("env"), String::from("prod")),
                (String::from("zone"), String::from("zone_a")),
            ]),
        },
        TelemetryMetric {
            name: String::from("gift_tcb_verdicts_accepted"),
            help: String::from("Total accepted TCB certificates"),
            value: 17,
            labels: BTreeMap::from([(String::from("verifier"), String::from("gift-verifier"))]),
        },
    ];

    let export_first = TelemetryExport::from_metrics("gift-ops-gateway", &metrics);
    let export_second = TelemetryExport::from_metrics("gift-ops-gateway", &metrics);
    assert_eq!(
        export_first.otlp_json, export_second.otlp_json,
        "OTLP JSON rendering must be deterministic"
    );

    let (addr, collector) = spawn_otlp_collector(2);

    let resp_first = send_http_request(
        addr,
        "POST",
        "/v1/metrics",
        Some("application/json"),
        &export_first.otlp_json,
    );
    assert_eq!(resp_first.status_code, 200);
    assert_eq!(resp_first.body, r#"{"partialSuccess":{}}"#);

    let resp_second = send_http_request(
        addr,
        "POST",
        "/v1/metrics",
        Some("application/json"),
        &export_second.otlp_json,
    );
    assert_eq!(resp_second.status_code, 200);
    assert_eq!(resp_second.body, r#"{"partialSuccess":{}}"#);

    let captured = collector.join().expect("OTLP collector thread join");
    assert_eq!(captured.len(), 2);

    assert_eq!(captured[0].request_line, "POST /v1/metrics HTTP/1.1");
    assert_eq!(captured[0].content_type, "application/json");
    assert_eq!(captured[0].body, export_first.otlp_json);
    assert_eq!(
        captured[0].body, captured[1].body,
        "repeated TCP OTLP JSON exports must deliver byte-identical payloads"
    );

    let payload = &captured[0].body;
    assert!(payload.contains(r#""resourceMetrics""#));
    assert!(payload.contains(r#""key": "service.name""#));
    assert!(payload.contains(r#""stringValue": "gift-ops-gateway""#));
    assert!(payload.contains(r#""scope": { "name": "gift-ops-core" }"#));
    assert!(payload.contains(r#""name": "gift_vm_fuel_consumed""#));
    assert!(payload.contains(r#""asInt": "42000""#));
    assert!(payload.contains(r#""key": "env", "value": { "stringValue": "prod" }"#));
    assert!(payload.contains(r#""key": "zone", "value": { "stringValue": "zone_a" }"#));
    assert!(payload.contains(r#""name": "gift_tcb_verdicts_accepted""#));
    assert!(payload.contains(r#""asInt": "17""#));
}
