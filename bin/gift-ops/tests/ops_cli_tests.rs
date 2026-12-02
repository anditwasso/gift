// SPDX-License-Identifier: MPL-2.0
use std::process::Command;

fn run_ok(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gift-ops"))
        .args(args)
        .output()
        .expect("execute gift-ops binary");
    assert!(
        out.status.success(),
        "gift-ops {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_err(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gift-ops"))
        .args(args)
        .output()
        .expect("execute gift-ops binary");
    assert!(
        !out.status.success(),
        "gift-ops {:?} unexpectedly succeeded: {}",
        args,
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn parses_help_and_version() {
    assert!(run_ok(&[]).contains("gift-ops"));
    for f in ["--help", "-h", "help"] {
        assert!(run_ok(&[f]).contains("gift-ops"));
    }
    for f in ["-V", "--version"] {
        assert!(run_ok(&[f]).starts_with("gift-ops "));
    }
}

#[test]
fn routes_all_nine_ops_subcommands() {
    let cases = [
        ("pkg", "gfcas2_lock_digest:"),
        ("sysroot", "abi_key:"),
        ("ddc", "BIT_EXACT_AGREEMENT"),
        ("publish", "receipt_digest:"),
        ("pitr", "post_shred_merkle_root:"),
        ("chaos", "all_recovered=true"),
        ("telemetry", "gift_ops_livez"),
        ("sbom", "\"spdxVersion\": \"SPDX-2.3\""),
        ("calibrate", "p99_ns:"),
    ];
    assert_eq!(cases.len(), 9);
    for (name, marker) in cases {
        let out = run_ok(&[name, "--dry-run"]);
        assert!(
            out.contains(marker),
            "subcommand `{name}` output missing `{marker}`: {out}"
        );
    }
}

#[test]
fn pkg_prints_64_char_hex_gfcas2_lock_digest() {
    let out = run_ok(&["pkg"]);
    let hex = out
        .lines()
        .find_map(|l| l.strip_prefix("gfcas2_lock_digest: "))
        .expect("digest line present");
    assert_eq!(hex.len(), 64);
    assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn sbom_supports_spdx_and_cyclonedx_formats() {
    let spdx = run_ok(&["sbom", "--format", "spdx"]);
    assert!(
        spdx.contains("\"spdxVersion\": \"SPDX-2.3\"") && spdx.contains("pkg:gift/gift-http@0.2.0")
    );
    let cdx = run_ok(&["sbom", "--format", "cyclonedx"]);
    assert!(
        cdx.contains("\"bomFormat\": \"CycloneDX\"")
            && cdx.contains("\"specVersion\": \"1.5\"")
            && cdx.contains("pkg:gift/gift-http@0.2.0")
    );
    assert!(run_err(&["sbom", "--format", "xml"]).contains("unsupported sbom format"));
}

#[test]
fn ddc_and_pitr_enforce_six_lanes_and_shred_tombstones() {
    let ddc = run_ok(&["ddc"]);
    assert!(ddc.contains("BIT_EXACT_AGREEMENT") && ddc.contains("paths: 6"));
    let pitr = run_ok(&["pitr"]);
    assert!(
        pitr.contains("tombstone_gate=PASS")
            && pitr.contains("purged_records: 2")
            && pitr.contains("post_shred_merkle_root: ")
    );
}

#[test]
fn telemetry_supports_otlp_sre_metrics_and_rejects_unknown_subcommand() {
    let otlp = run_ok(&["telemetry", "--format=otlp"]);
    assert!(otlp.contains("\"resourceMetrics\"") && otlp.contains("\"service.name\""));
    let sre = run_ok(&["telemetry", "--format", "metrics"]);
    assert!(sre.contains("gift_ops_request_latency_seconds_bucket"));
    assert!(sre.contains("gift_ops_fuel_consumed_total"));
    assert!(run_err(&["unknown-op"]).contains("unknown gift-ops subcommand"));
}

#[test]
fn doctor_reports_version_tcb_posture_and_deterministic_digest() {
    let text = run_ok(&["doctor"]);
    assert!(text.contains("overall_healthy=true"));
    assert!(text.contains("HARDENED_ZERO_UNSAFE"));
    let hex = text
        .lines()
        .find_map(|l| l.strip_prefix("self_check_digest: "))
        .expect("self_check_digest present");
    assert_eq!(hex.len(), 64);
    assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));

    let json = run_ok(&["doctor", "--format=json"]);
    assert!(json.contains("\"overall_healthy\": true"));
    assert!(json.contains("\"posture_level\": \"HARDENED_ZERO_UNSAFE\""));
    assert!(run_err(&["doctor", "--format", "yaml"]).contains("unsupported doctor format"));
}

#[test]
fn probe_renders_livez_readyz_metrics_and_state_transitions() {
    let ready = run_ok(&["probe", "--path", "/readyz"]);
    assert!(ready.starts_with("HTTP/1.1 200"));
    assert!(ready.contains("\"status\": \"ok\""));

    let draining_readyz = run_ok(&["probe", "--path=/readyz", "--draining"]);
    assert!(draining_readyz.starts_with("HTTP/1.1 503"));
    assert!(draining_readyz.contains("shutdown_draining"));

    let draining_livez = run_ok(&["probe", "--path=/livez", "--draining"]);
    assert!(draining_livez.starts_with("HTTP/1.1 200"));

    let deadlock_livez = run_ok(&["probe", "--path=/livez", "--deadlock"]);
    assert!(deadlock_livez.starts_with("HTTP/1.1 503"));

    let metrics = run_ok(&["probe", "--path=/metrics"]);
    assert!(metrics.starts_with("HTTP/1.1 200"));
    assert!(metrics.contains("text/plain; version=0.0.4; charset=utf-8"));
    assert!(metrics.contains("gift_ops_request_latency_seconds_count"));

    assert!(run_err(&["probe", "--path", "/nope"]).contains("unknown probe path"));
    assert!(run_err(&["probe", "--path"]).contains("missing value for --path"));
}

#[test]
fn replay_verifies_gftrec01_chain_and_tamper_rejection() {
    let out = run_ok(&["replay"]);
    assert!(out.contains("format=GFTREC01"));
    assert!(out.contains("frames_verified: 3"));
    assert!(out.contains("tamper_rejected: true"));
    let hex = out
        .lines()
        .find_map(|l| l.strip_prefix("tip_checksum: "))
        .expect("tip_checksum line");
    assert_eq!(hex.len(), 64);
}
