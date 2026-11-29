//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::render_helpers::sha256_hex;
use super::*;

fn sample_gift_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "src/turbine_ctrl.gift".to_string(),
        r#"
module turbine_ctrl;
use std.io;
use std.time;

design TurbineSafety {
    state Idle: bool;
    state Running: bool;
    state EmergencyStop: bool;
    state pressure_bar: i64;
    on StartTurbine when pressure_bar >= 10 && !EmergencyStop -> Running;
    on TripOverspeed when pressure_bar > 120 || EmergencyStop -> EmergencyStop;
    spec pressure_bar <= 150;
}

fn compute_setpoint(pressure: i64) -> i64 {
    pressure
}

pub fn telemetry_dispatch(token: Secret<String>) with IO, Clock -> bool {
    true
}

extern host_plc_driver;
"#
        .to_string(),
    );
    files
}

fn sample_gift_toml() -> &'static str {
    r#"
[package]
name = "turbine-safety-ops"
version = "1.2.0"

[workspace]
members = ["crates/turbine-core", "crates/turbine-io"]

[dependencies]
gift-numerics = "1.0.0"
gift-telemetry = { version = "0.9.4" }
"#
}

fn has_balanced_delimiters(s: &str, open: char, close: char) -> bool {
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut prev_escape = false;
    for ch in s.chars() {
        if in_string {
            if prev_escape {
                prev_escape = false;
            } else if ch == '\\' {
                prev_escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            continue;
        }
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
    }
    depth == 0 && !in_string
}

#[test]
fn generates_all_four_artifacts_deterministically() {
    let files = sample_gift_files();
    let toml = Some(sample_gift_toml());

    let first = generate_industrial_ops_diagrams("TurbineOps", &files, toml);
    let second = generate_industrial_ops_diagrams("TurbineOps", &files, toml);

    assert_eq!(first.len(), 4);
    assert_eq!(first, second);
    assert_eq!(first[0].id, "sysml_v2_mbse");
    assert_eq!(first[1].id, "plcopen_iec61131_sfc");
    assert_eq!(first[2].id, "cyclonedx_slsa_sbom");
    assert_eq!(first[3].id, "prod_observability_sigterm");

    for artifact in &first {
        assert!(!artifact.title.is_empty());
        assert!(!artifact.purpose.is_empty());
        assert!(!artifact.nodes.is_empty());
        assert!(!artifact.edges.is_empty());
        assert!(artifact.mermaid.starts_with("flowchart "));
        assert!(artifact.dot.starts_with("digraph "));
        assert!(artifact.dot.trim_end().ends_with('}'));
        assert!(!artifact.extra_format_name.is_empty());
        assert!(!artifact.extra_format_ext.is_empty());
        assert!(!artifact.extra_format_body.is_empty());
    }
}

#[test]
fn sysml_v2_artifact_contains_valid_omg_constructs() {
    let files = sample_gift_files();
    let artifacts =
        generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
    let sysml = &artifacts[0];

    assert_eq!(sysml.extra_format_ext, "sysml");
    let body = &sysml.extra_format_body;
    assert!(body.contains("package TurbineOpsModel {"));
    assert!(body.contains("private import ScalarValues::*;"));
    assert!(body.contains("part def TurbineSafetyController {"));
    assert!(body.contains("state def TurbineSafetyStates {"));
    assert!(body.contains("requirement def Req_TurbineSafety_1 {"));
    assert!(body.contains("constraint def Con_TurbineSafety_1 {"));
    assert!(body.contains("require constraint "));
    assert!(body.contains("transition T_StartTurbine_0"));
    assert!(body.contains("satisfy requirement Req_TurbineSafety_1;"));
    assert!(has_balanced_delimiters(body, '{', '}'));
}

#[test]
fn plcopen_xml_artifact_contains_valid_iec61131_sfc_and_st() {
    let files = sample_gift_files();
    let artifacts =
        generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
    let plc = &artifacts[1];

    assert_eq!(plc.extra_format_ext, "xml");
    let xml = &plc.extra_format_body;
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<project xmlns=\"http://www.plcopen.org/xml/tc6_0201\">"));
    assert!(xml.contains("</project>"));
    assert!(xml.contains("<sfc>"));
    assert!(xml.contains("</sfc>"));
    assert!(xml.contains("<step localId=\"1\" name=\"INIT\" initialStep=\"true\">"));
    assert!(xml.contains("</step>"));
    assert!(xml.contains("<transition localId="));
    assert!(xml.contains("</transition>"));
    assert!(xml.contains("<ST><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">"));
    // Verify Gift guard operators were translated to IEC 61131-3 ST and XML-escaped
    assert!(xml.contains("pressure_bar &gt;= 10 AND NOT EmergencyStop"));
    assert!(xml.contains("pressure_bar &gt; 120 OR EmergencyStop"));
    assert!(xml.contains("FB_TurbineSafety"));
}

#[test]
fn cyclonedx_sbom_is_valid_1_5_json_with_real_sha256_and_slsa() {
    // Verify FIPS 180-4 SHA-256 against canonical empty-string vector
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );

    let files = sample_gift_files();
    let artifacts =
        generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
    let sbom = &artifacts[2];

    assert_eq!(sbom.extra_format_ext, "cdx.json");
    let body = &sbom.extra_format_body;
    assert!(body.contains("\"bomFormat\": \"CycloneDX\""));
    assert!(body.contains("\"specVersion\": \"1.5\""));
    assert!(body.contains("\"serialNumber\": \"urn:uuid:"));
    assert!(body.contains("\"name\": \"turbine-safety-ops\""));
    assert!(body.contains("\"version\": \"1.2.0\""));
    assert!(body.contains("\"name\": \"gift-numerics\""));
    assert!(body.contains("\"name\": \"gift-telemetry\""));
    assert!(body.contains("\"alg\": \"SHA-256\""));
    assert!(body.contains("slsa:buildType"));
    assert!(body.contains("\"formulation\": ["));
    assert!(body.contains("host_plc_driver"));
    assert!(has_balanced_delimiters(body, '{', '}'));
    assert!(has_balanced_delimiters(body, '[', ']'));
}

#[test]
fn observability_sigterm_artifact_covers_w3c_and_graceful_drain() {
    let files = sample_gift_files();
    let artifacts =
        generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
    let obs = &artifacts[3];

    assert_eq!(obs.extra_format_ext, "obs.json");
    let body = &obs.extra_format_body;
    assert!(body.contains("\"propagators\": [\"traceparent\", \"tracestate\", \"baggage\"]"));
    assert!(body.contains("\"secretsDetectedInSource\": true"));
    assert!(body.contains("\"turbine_ctrl\""));
    assert!(body.contains("\"SIGTERM_RECEIVED\""));
    assert!(body.contains("\"READINESS_FAIL_503\""));
    assert!(body.contains("\"DRAIN_INFLIGHT_LEASES\""));
    assert!(body.contains("\"FLUSH_TELEMETRY_OTLP\""));
    assert!(body.contains("\"CHECKPOINT_LEDGER\""));
    assert!(body.contains("\"EXIT_0\""));
    assert!(body.contains("\"timeoutFallback\": \"FORCE_ABORT_143\""));
    assert!(obs.mermaid.contains("sigterm_received"));
    assert!(obs.mermaid.contains("otel_collector"));
    assert!(obs.dot.contains("ingress_w3c"));
    assert!(has_balanced_delimiters(body, '{', '}'));
    assert!(has_balanced_delimiters(body, '[', ']'));
}

#[test]
fn handles_empty_project_inputs_cleanly() {
    let empty = BTreeMap::new();
    let artifacts = generate_industrial_ops_diagrams("EmptyPlant", &empty, None);
    assert_eq!(artifacts.len(), 4);
    assert!(
        artifacts[0]
            .extra_format_body
            .contains("package EmptyPlantModel {")
    );
    assert!(artifacts[1].extra_format_body.contains("<sfc>"));
    assert!(
        artifacts[2]
            .extra_format_body
            .contains("\"specVersion\": \"1.5\"")
    );
    assert!(
        artifacts[3]
            .extra_format_body
            .contains("\"secretsDetectedInSource\": false")
    );
}
