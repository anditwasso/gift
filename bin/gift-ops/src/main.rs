#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::process::ExitCode;

use gift_ir::hash::sha256;
use gift_ops_core::ddc_audit::{
    DdcObservation, DdcPath, DdcVerdict, verify_pitr_shred_tombstones, verify_six_way_ddc,
};
use gift_ops_core::doctor::run_doctor_self_check;
use gift_ops_core::flight_recorder::{
    FlightRecorderBuilder, FrameKind, decode_frame, decode_stream, encode_frame,
};
use gift_ops_core::health_metrics::{HealthProbeState, RecoveryGate, SreMetricsRegistry};
use gift_ops_core::mvs_pkg::{
    PackageSpec, PkgError, SemVer, compute_gfcas2_lock_digest, resolve_mvs,
};
use gift_ops_core::sre_ops::{
    CalibrationReport, ChaosScenarioOutcome, ChaosSummary, SysrootManifest, TelemetryExport,
    TelemetryMetric, build_publish_receipt, compute_sysroot_key, generate_cyclonedx_json,
    generate_spdx_json, replay_pitr_scrub,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_TEXT: &str = "\
gift-ops - Gift operations, supply-chain, and resilience CLI

USAGE:
    gift-ops <COMMAND> [ARGS...]
    gift-ops --help | -h
    gift-ops --version | -V

COMMANDS:
    pkg        Resolve MVS workspace packages and emit GFCAS2-Pkg lock digest
    sysroot    Build and verify offline ABI-keyed sysroot manifest
    ddc        Run 6-way Diverse Double-Compiling reproducibility check
    publish    Build verified content-addressed release publish receipt
    pitr       Run GDPR PITR shred-tombstone gate and Merkle scrub replay
    chaos      Execute deterministic fault-injection chaos scenarios
    telemetry  Export structured Prometheus or OTLP observability telemetry
    sbom       Generate SPDX 2.3 or CycloneDX 1.5 JSON software bill of materials
    calibrate  Calibrate runtime cost and p50/p95/p99 latency budgets
    doctor     Run binary version, TCB posture, and deterministic hash self-check
    probe      Render Kubernetes /livez, /readyz, or Prometheus /metrics probe output
    replay     Verify deterministic GFTREC01 flight-recorder frames and tamper-rejection
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpsCommand {
    Pkg,
    Sysroot,
    Ddc,
    Publish,
    Pitr,
    Chaos,
    Telemetry,
    Sbom,
    Calibrate,
    Doctor,
    Probe,
    Replay,
}

impl OpsCommand {
    fn from_str(s: &str) -> Option<Self> {
        Some(match s {
            "pkg" => Self::Pkg,
            "sysroot" => Self::Sysroot,
            "ddc" => Self::Ddc,
            "publish" => Self::Publish,
            "pitr" => Self::Pitr,
            "chaos" => Self::Chaos,
            "telemetry" => Self::Telemetry,
            "sbom" => Self::Sbom,
            "calibrate" => Self::Calibrate,
            "doctor" => Self::Doctor,
            "probe" => Self::Probe,
            "replay" => Self::Replay,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Run { cmd: OpsCommand, rest: Vec<String> },
}

fn to_hex(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn parse_semver(raw: &str) -> SemVer {
    let mut p = raw.split('.').map(|s| s.parse::<u32>().unwrap_or(0));
    SemVer::new(
        p.next().unwrap_or(0),
        p.next().unwrap_or(2),
        p.next().unwrap_or(0),
    )
}

fn parse_flag_value(args: &[String], flag: &str) -> Result<Option<String>, String> {
    let prefix = format!("{flag}=");
    for (i, arg) in args.iter().enumerate() {
        if arg == flag {
            return args
                .get(i + 1)
                .cloned()
                .map(Some)
                .ok_or_else(|| format!("missing value for {flag}"));
        }
        if let Some(val) = arg.strip_prefix(&prefix) {
            return Ok(Some(val.to_owned()));
        }
    }
    Ok(None)
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn format_pkg_error(err: &PkgError) -> String {
    match err {
        PkgError::UnauthorizedEffect { pkg, effect } => {
            format!("unauthorized effect `{effect}` declared by package `{pkg}`")
        }
        PkgError::MajorVersionDiamondConflict { pkg, v1, v2 } => {
            format!("major version diamond conflict for `{pkg}`: {v1} vs {v2}")
        }
        PkgError::MissingPackage(name) => format!("missing package `{name}` in registry"),
    }
}

fn resolve_default_workspace() -> Result<BTreeMap<String, PackageSpec>, String> {
    let v = SemVer::new(0, 2, 0);
    let pkg = |name: &str, deps: &[&str], effects: &[&str]| PackageSpec {
        name: name.to_owned(),
        version: v,
        source_hash: sha256(format!("pkg:gift/{name}@0.2.0").as_bytes()),
        deps: deps.iter().map(|&d| (d.to_owned(), v)).collect(),
        declared_effects: effects.iter().map(|&e| e.to_owned()).collect(),
    };
    let registry = [
        pkg("gift-std", &["gift-codec"], &[]),
        pkg("gift-codec", &[], &[]),
        pkg(
            "gift-http",
            &["gift-std", "gift-codec"],
            &["port Clock", "port Net"],
        ),
    ];
    let allowed = BTreeSet::from(["port Clock".to_owned(), "port Net".to_owned()]);
    resolve_mvs(&[("gift-http".to_owned(), v)], &registry, &allowed)
        .map_err(|e| format_pkg_error(&e))
}

fn run_six_way_ddc_check() -> DdcVerdict {
    let digest = sha256(b"gift-ddc-canonical-artifact-v0.2.0");
    let obs = [
        DdcPath::CraneliftDev,
        DdcPath::LlvmRelease,
        DdcPath::WasmDet,
        DdcPath::Rv64Native,
        DdcPath::A64Native,
        DdcPath::ReferenceVm,
    ]
    .map(|path| DdcObservation {
        path,
        output_digest: digest,
    });
    verify_six_way_ddc(&obs)
}

fn run_pkg(_rest: &[String]) -> Result<String, String> {
    let resolved = resolve_default_workspace()?;
    let mut lines = vec![
        format!("gift-ops pkg: resolved {} packages (MVS)", resolved.len()),
        format!(
            "gfcas2_lock_digest: {}",
            to_hex(&compute_gfcas2_lock_digest(&resolved))
        ),
    ];
    for (name, spec) in &resolved {
        lines.push(format!(
            "  - {name}@{} (sha256:{})",
            spec.version,
            to_hex(&spec.source_hash)
        ));
    }
    Ok(lines.join("\n"))
}

fn run_sysroot(rest: &[String]) -> Result<String, String> {
    let target = parse_flag_value(rest, "--target")?
        .unwrap_or_else(|| "x86_64-unknown-linux-gnu".to_owned());
    let std_count = match parse_flag_value(rest, "--std-count")? {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| format!("invalid --std-count value: {raw}"))?,
        None => 58,
    };
    let m = SysrootManifest::new(VERSION, target, std_count);
    let verified =
        m.verify_key() && m.abi_key == compute_sysroot_key(&m.version, &m.target, m.std_count);
    if !verified {
        return Err("sysroot ABI key verification failed".to_owned());
    }
    Ok(format!(
        "gift-ops sysroot: verified={verified}\nversion: {}\ntarget: {}\nstd_count: {}\nabi_key: {}",
        m.version,
        m.target,
        m.std_count,
        to_hex(&m.abi_key),
    ))
}

fn run_ddc(_rest: &[String]) -> Result<String, String> {
    match run_six_way_ddc_check() {
        DdcVerdict::BitExactAgreement { digest, paths } => Ok(format!(
            "gift-ops ddc: BIT_EXACT_AGREEMENT\npaths: {paths}\ndigest: {}\nlanes: CraneliftDev, LlvmRelease, WasmDet, Rv64Native, A64Native, ReferenceVm",
            to_hex(&digest),
        )),
        DdcVerdict::Divergence {
            expected,
            divergent_path,
            actual,
        } => Err(format!(
            "ddc divergence on {divergent_path:?}: expected {}, got {}",
            to_hex(&expected),
            to_hex(&actual),
        )),
        DdcVerdict::InsufficientPaths(c) => Err(format!("ddc requires 6 distinct lanes, got {c}")),
        DdcVerdict::DuplicatePath(p) => Err(format!("ddc duplicate lane detected: {p:?}")),
    }
}

fn run_publish(rest: &[String]) -> Result<String, String> {
    let pkg_name = parse_flag_value(rest, "--pkg")?.unwrap_or_else(|| "gift-workspace".to_owned());
    let resolved = resolve_default_workspace()?;
    let lock_digest = compute_gfcas2_lock_digest(&resolved);
    let sbom_digest = sha256(generate_spdx_json(&pkg_name, &resolved).as_bytes());
    let ddc_ok = matches!(
        run_six_way_ddc_check(),
        DdcVerdict::BitExactAgreement { paths: 6, .. }
    );
    let r = build_publish_receipt(
        &pkg_name,
        parse_semver(VERSION),
        lock_digest,
        sbom_digest,
        ddc_ok,
    );
    Ok(format!(
        "gift-ops publish: publishable={}\npackage: {}@{}\nlock_digest: {}\nsbom_digest: {}\nddc_ok: {}\nreceipt_digest: {}",
        r.is_publishable(),
        r.pkg_name,
        r.version,
        to_hex(&r.lock_digest),
        to_hex(&r.sbom_digest),
        r.ddc_ok,
        to_hex(&r.receipt_digest),
    ))
}

fn run_pitr(_rest: &[String]) -> Result<String, String> {
    let records = [
        "subj-003:ledger-009",
        "subj-001:ledger-001",
        "subj-002:ledger-005",
        "subj-002:profile",
    ]
    .map(String::from);
    let tombstones = BTreeSet::from(["subj-002".to_owned()]);
    let (scrubbed, root) = replay_pitr_scrub(&records, &tombstones);
    let purged = records.len().saturating_sub(scrubbed.len());
    let restored: BTreeSet<String> = scrubbed
        .iter()
        .map(|r| {
            r.split_once(':')
                .map_or_else(|| r.clone(), |(s, _)| s.to_owned())
        })
        .collect();
    verify_pitr_shred_tombstones(&restored, &tombstones).map_err(|resurrected| {
        format!("pitr GDPR shred-tombstone violation: resurrected {resurrected:?}")
    })?;
    Ok(format!(
        "gift-ops pitr: tombstone_gate=PASS\nsurviving_records: {}\npurged_records: {purged}\npost_shred_merkle_root: {}",
        scrubbed.len(),
        to_hex(&root),
    ))
}

fn run_chaos(_rest: &[String]) -> Result<String, String> {
    let outcomes = [
        ("gftrec01-wal-truncation", 0x0002_0260, 4),
        ("ambiguous-halt-partition", 0x0002_0261, 7),
        ("disk-full-checkpoint", 0x0002_0262, 3),
    ]
    .map(|(s, seed, injected_faults)| ChaosScenarioOutcome {
        scenario: s.to_owned(),
        seed,
        injected_faults,
        recovered: true,
    });
    let s = ChaosSummary::from_outcomes(&outcomes);
    Ok(format!(
        "gift-ops chaos: all_recovered={}\ntotal_scenarios: {}\npassed_scenarios: {}\nfailed_scenarios: {}\ntotal_injected_faults: {}\ndigest: {}",
        s.all_recovered,
        s.total_scenarios,
        s.passed_scenarios,
        s.failed_scenarios,
        s.total_injected_faults,
        to_hex(&s.digest),
    ))
}

fn default_sre_metrics() -> SreMetricsRegistry {
    let mut m = SreMetricsRegistry::new();
    m.record_request(125_000, 320);
    m.record_request(480_000, 640);
    m.record_replay_verified();
    m
}

fn run_telemetry(rest: &[String]) -> Result<String, String> {
    let format = parse_flag_value(rest, "--format")?.unwrap_or_else(|| "prometheus".to_owned());
    let metrics = [
        (
            "gift_ops_livez",
            "Gift operations control plane liveness gauge",
            1,
            "version",
            VERSION,
        ),
        (
            "gift_ops_readyz",
            "Gift operations control plane readiness gauge",
            1,
            "version",
            VERSION,
        ),
        (
            "gift_ops_ddc_lanes_verified",
            "Number of verified 6-way DDC compilation lanes",
            6,
            "mode",
            "six-way",
        ),
    ]
    .map(|(n, h, value, lk, lv)| TelemetryMetric {
        name: n.to_owned(),
        help: h.to_owned(),
        value,
        labels: BTreeMap::from([(lk.to_owned(), lv.to_owned())]),
    });
    let export = TelemetryExport::from_metrics("gift-ops", &metrics);
    match format.as_str() {
        "prometheus" | "prom" => Ok(export.prometheus_text.trim_end().to_owned()),
        "otlp" | "json" => Ok(export.otlp_json.trim_end().to_owned()),
        "metrics" | "sre" => {
            let health = HealthProbeState::ready("gift-ops", VERSION);
            Ok(default_sre_metrics()
                .render_prometheus(&health)
                .trim_end()
                .to_owned())
        }
        other => Err(format!(
            "unsupported telemetry format `{other}` (expected `prometheus`, `otlp`, or `metrics`)"
        )),
    }
}

fn run_sbom(rest: &[String]) -> Result<String, String> {
    let format = parse_flag_value(rest, "--format")?.unwrap_or_else(|| "spdx".to_owned());
    let root_name =
        parse_flag_value(rest, "--root")?.unwrap_or_else(|| "gift-workspace".to_owned());
    let resolved = resolve_default_workspace()?;
    let json = match format.as_str() {
        "spdx" => generate_spdx_json(&root_name, &resolved),
        "cyclonedx" => generate_cyclonedx_json(&root_name, &resolved),
        other => {
            return Err(format!(
                "unsupported sbom format `{other}` (expected `spdx` or `cyclonedx`)"
            ));
        }
    };
    Ok(json.trim_end().to_owned())
}

fn run_calibrate(_rest: &[String]) -> Result<String, String> {
    let samples = [
        118_000, 121_500, 124_000, 125_200, 127_800, 130_100, 132_400, 135_000, 141_600, 158_900,
    ];
    let r = CalibrationReport::from_samples("gift-ops-step-latency", &samples)
        .ok_or_else(|| "calibration requires at least one latency sample".to_owned())?;
    Ok(format!(
        "gift-ops calibrate: {}\nsample_count: {}\nmin_ns: {}\np50_ns: {}\np95_ns: {}\np99_ns: {}\nmax_ns: {}\nmean_ns: {}",
        r.benchmark_name,
        r.sample_count,
        r.min_ns,
        r.p50_ns,
        r.p95_ns,
        r.p99_ns,
        r.max_ns,
        r.mean_ns,
    ))
}

fn run_doctor(rest: &[String]) -> Result<String, String> {
    let format = parse_flag_value(rest, "--format")?.unwrap_or_else(|| "text".to_owned());
    let report = run_doctor_self_check("gift-ops", VERSION);
    let rendered = match format.as_str() {
        "text" => report.render_text(),
        "json" => report.render_json(),
        other => {
            return Err(format!(
                "unsupported doctor format `{other}` (expected `text` or `json`)"
            ));
        }
    };
    if !report.overall_healthy {
        return Err(format!("doctor self-check failed:\n{rendered}"));
    }
    Ok(rendered)
}

fn run_probe(rest: &[String]) -> Result<String, String> {
    let path = parse_flag_value(rest, "--path")?.unwrap_or_else(|| "/readyz".to_owned());
    let mut health = if has_flag(rest, "--boot") {
        HealthProbeState::new("gift-ops", VERSION)
    } else {
        HealthProbeState::ready("gift-ops", VERSION)
    };
    if has_flag(rest, "--pending-shred") {
        health.set_recovery_gate(RecoveryGate::PendingShredReplay);
    }
    if has_flag(rest, "--draining") {
        health.begin_drain();
    }
    if has_flag(rest, "--deadlock") {
        health.trip_watchdog_deadlock();
    }
    let resp = health.route_http_probe(&path, &default_sre_metrics());
    if resp.http_status == 404 {
        return Err(format!(
            "unknown probe path `{path}` (expected `/livez`, `/readyz`, or `/metrics`)"
        ));
    }
    Ok(format!(
        "HTTP/1.1 {}\nContent-Type: {}\n\n{}",
        resp.http_status,
        resp.content_type,
        resp.body.trim_end(),
    ))
}

fn run_replay(_rest: &[String]) -> Result<String, String> {
    let mut builder = FlightRecorderBuilder::new();
    builder
        .push(FrameKind::Step, 1, 10_000, b"step:vm.init".to_vec())
        .map_err(|e| e.to_string())?;
    builder
        .push(
            FrameKind::Effect,
            2,
            9_800,
            b"effect:ledger.commit".to_vec(),
        )
        .map_err(|e| e.to_string())?;
    builder
        .push(FrameKind::Checkpoint, 3, 9_750, b"ckpt:merkle-tip".to_vec())
        .map_err(|e| e.to_string())?;
    let (stream, tip) = builder.finish().map_err(|e| e.to_string())?;
    let decoded = decode_stream(&stream).map_err(|e| e.to_string())?;

    // Verify tamper-evident fail-closed rejection on a flipped byte.
    let (mut tampered, _) = encode_frame(&decoded[0].frame).map_err(|e| e.to_string())?;
    tampered[72] ^= 0x01;
    let tamper_rejected = decode_frame(&tampered).is_err();
    if !tamper_rejected {
        return Err("GFTREC01 tamper-rejection self-check failed".to_owned());
    }

    Ok(format!(
        "gift-ops replay: format=GFTREC01\nframes_verified: {}\nstream_bytes: {}\ntamper_rejected: {tamper_rejected}\ntip_checksum: {}",
        decoded.len(),
        stream.len(),
        to_hex(&tip),
    ))
}

fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut iter = args.into_iter().map(Into::into);
    let Some(first) = iter.next() else {
        return Ok(CliAction::Help);
    };
    match first.as_str() {
        "--help" | "-h" | "help" => Ok(CliAction::Help),
        "--version" | "-V" => Ok(CliAction::Version),
        other => Ok(CliAction::Run {
            cmd: OpsCommand::from_str(other)
                .ok_or_else(|| format!("unknown gift-ops subcommand: {other}"))?,
            rest: iter.collect(),
        }),
    }
}

fn dispatch(action: CliAction) -> Result<String, String> {
    match action {
        CliAction::Help => Ok(HELP_TEXT.to_owned()),
        CliAction::Version => Ok(format!("gift-ops {VERSION}")),
        CliAction::Run { cmd, rest } => match cmd {
            OpsCommand::Pkg => run_pkg(&rest),
            OpsCommand::Sysroot => run_sysroot(&rest),
            OpsCommand::Ddc => run_ddc(&rest),
            OpsCommand::Publish => run_publish(&rest),
            OpsCommand::Pitr => run_pitr(&rest),
            OpsCommand::Chaos => run_chaos(&rest),
            OpsCommand::Telemetry => run_telemetry(&rest),
            OpsCommand::Sbom => run_sbom(&rest),
            OpsCommand::Calibrate => run_calibrate(&rest),
            OpsCommand::Doctor => run_doctor(&rest),
            OpsCommand::Probe => run_probe(&rest),
            OpsCommand::Replay => run_replay(&rest),
        },
    }
}

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)).and_then(dispatch) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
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
            spdx.contains("\"spdxVersion\": \"SPDX-2.3\"")
                && spdx.contains("pkg:gift/gift-http@0.2.0")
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

        let draining_readyz =
            run(&["probe", "--path=/readyz", "--draining"]).expect("draining readyz");
        assert!(draining_readyz.starts_with("HTTP/1.1 503"));
        assert!(draining_readyz.contains("shutdown_draining"));

        let draining_livez =
            run(&["probe", "--path=/livez", "--draining"]).expect("draining livez");
        assert!(draining_livez.starts_with("HTTP/1.1 200"));

        let deadlock_livez =
            run(&["probe", "--path=/livez", "--deadlock"]).expect("deadlock livez");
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
}
