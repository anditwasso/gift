// SPDX-License-Identifier: MPL-2.0
use super::{CliAction, OpsCommand, dispatch, parse_args};

fn run(args: &[&str]) -> Result<String, String> {
    dispatch(parse_args(args.iter().copied()).expect("valid"))
}

#[test]
fn parses_help_and_version() {
    assert_eq!(parse_args(Vec::<String>::new()), Ok(CliAction::Help));
    for f in ["--help", "-h", "help"] {
        assert_eq!(parse_args([f]), Ok(CliAction::Help));
    }
    for f in ["-V", "--version"] {
        assert_eq!(parse_args([f]), Ok(CliAction::Version));
    }
    assert!(
        dispatch(CliAction::Help)
            .expect("help succeeds")
            .contains("gift-ops")
    );
    assert!(
        dispatch(CliAction::Version)
            .expect("version succeeds")
            .starts_with("gift-ops ")
    );
}

#[test]
fn routes_all_nine_ops_subcommands() {
    let cases = [
        ("pkg", OpsCommand::Pkg, "gfcas2_lock_digest:"),
        ("sysroot", OpsCommand::Sysroot, "abi_key:"),
        ("ddc", OpsCommand::Ddc, "BIT_EXACT_AGREEMENT"),
        ("publish", OpsCommand::Publish, "receipt_digest:"),
        ("pitr", OpsCommand::Pitr, "post_shred_merkle_root:"),
        ("chaos", OpsCommand::Chaos, "all_recovered=true"),
        ("telemetry", OpsCommand::Telemetry, "gift_ops_livez"),
        ("sbom", OpsCommand::Sbom, "\"spdxVersion\": \"SPDX-2.3\""),
        ("calibrate", OpsCommand::Calibrate, "p99_ns:"),
    ];
    assert_eq!(cases.len(), 9);
    for (name, expected, marker) in cases {
        let parsed = parse_args([name, "--dry-run"]).expect("valid ops subcommand");
        assert_eq!(
            parsed,
            CliAction::Run {
                cmd: expected,
                rest: vec!["--dry-run".to_owned()]
            }
        );
        let out = dispatch(parsed).expect("dispatch succeeds");
        assert!(
            out.contains(marker),
            "subcommand `{name}` output missing `{marker}`: {out}"
        );
    }
}

#[test]
fn pkg_prints_64_char_hex_gfcas2_lock_digest() {
    let out = run(&["pkg"]).expect("pkg succeeds");
    let hex = out
        .lines()
        .find_map(|l| l.strip_prefix("gfcas2_lock_digest: "))
        .expect("digest line present");
    assert_eq!(hex.len(), 64);
    assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn sbom_supports_spdx_and_cyclonedx_formats() {
    let spdx = run(&["sbom", "--format", "spdx"]).expect("spdx succeeds");
    assert!(
        spdx.contains("\"spdxVersion\": \"SPDX-2.3\"") && spdx.contains("pkg:gift/gift-http@0.2.0")
    );
    let cdx = run(&["sbom", "--format", "cyclonedx"]).expect("cyclonedx succeeds");
    assert!(
        cdx.contains("\"bomFormat\": \"CycloneDX\"")
            && cdx.contains("\"specVersion\": \"1.5\"")
            && cdx.contains("pkg:gift/gift-http@0.2.0")
    );
    assert!(
        run(&["sbom", "--format", "xml"])
            .expect_err("invalid format should fail")
            .contains("unsupported sbom format")
    );
}

#[test]
fn ddc_and_pitr_enforce_six_lanes_and_shred_tombstones() {
    let ddc = run(&["ddc"]).expect("ddc succeeds");
    assert!(ddc.contains("BIT_EXACT_AGREEMENT") && ddc.contains("paths: 6"));
    let pitr = run(&["pitr"]).expect("pitr succeeds");
    assert!(
        pitr.contains("tombstone_gate=PASS")
            && pitr.contains("purged_records: 2")
            && pitr.contains("post_shred_merkle_root: ")
    );
}

#[test]
fn telemetry_supports_otlp_sre_metrics_and_rejects_unknown_subcommand() {
    let otlp = run(&["telemetry", "--format=otlp"]).expect("otlp succeeds");
    assert!(otlp.contains("\"resourceMetrics\"") && otlp.contains("\"service.name\""));
    let sre = run(&["telemetry", "--format", "metrics"]).expect("metrics format succeeds");
    assert!(sre.contains("gift_ops_request_latency_seconds_bucket"));
    assert!(sre.contains("gift_ops_fuel_consumed_total"));
    assert!(
        parse_args(["unknown-op"])
            .expect_err("should fail")
            .contains("unknown gift-ops subcommand")
    );
}

#[test]
fn doctor_reports_version_tcb_posture_and_deterministic_digest() {
    let text = run(&["doctor"]).expect("doctor text succeeds");
    assert!(text.contains("overall_healthy=true"));
    assert!(text.contains("HARDENED_ZERO_UNSAFE"));
    let hex = text
        .lines()
        .find_map(|l| l.strip_prefix("self_check_digest: "))
        .expect("self_check_digest present");
    assert_eq!(hex.len(), 64);
    assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));

    let json = run(&["doctor", "--format=json"]).expect("doctor json succeeds");
    assert!(json.contains("\"overall_healthy\": true"));
    assert!(json.contains("\"posture_level\": \"HARDENED_ZERO_UNSAFE\""));
    assert!(
        run(&["doctor", "--format", "yaml"])
            .expect_err("invalid doctor format")
            .contains("unsupported doctor format")
    );
}

#[test]
fn probe_renders_livez_readyz_metrics_and_state_transitions() {
    let ready = run(&["probe", "--path", "/readyz"]).expect("readyz succeeds");
    assert!(ready.starts_with("HTTP/1.1 200"));
    assert!(ready.contains("\"status\": \"ok\""));

    let draining_readyz = run(&["probe", "--path=/readyz", "--draining"]).expect("draining readyz");
    assert!(draining_readyz.starts_with("HTTP/1.1 503"));
    assert!(draining_readyz.contains("shutdown_draining"));

    let draining_livez = run(&["probe", "--path=/livez", "--draining"]).expect("draining livez");
    assert!(draining_livez.starts_with("HTTP/1.1 200"));

    let deadlock_livez = run(&["probe", "--path=/livez", "--deadlock"]).expect("deadlock livez");
    assert!(deadlock_livez.starts_with("HTTP/1.1 503"));

    let metrics = run(&["probe", "--path=/metrics"]).expect("metrics probe");
    assert!(metrics.starts_with("HTTP/1.1 200"));
    assert!(metrics.contains("text/plain; version=0.0.4; charset=utf-8"));
    assert!(metrics.contains("gift_ops_request_latency_seconds_count"));

    assert!(
        run(&["probe", "--path", "/nope"])
            .expect_err("unknown probe path")
            .contains("unknown probe path")
    );
    assert!(
        run(&["probe", "--path"])
            .expect_err("missing flag value")
            .contains("missing value for --path")
    );
}

#[test]
fn replay_verifies_gftrec01_chain_and_tamper_rejection() {
    let out = run(&["replay"]).expect("replay succeeds");
    assert!(out.contains("format=GFTREC01"));
    assert!(out.contains("frames_verified: 3"));
    assert!(out.contains("tamper_rejected: true"));
    let hex = out
        .lines()
        .find_map(|l| l.strip_prefix("tip_checksum: "))
        .expect("tip_checksum line");
    assert_eq!(hex.len(), 64);
}
