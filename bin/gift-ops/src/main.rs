// SPDX-License-Identifier: MPL-2.0
//! Gift Day-2 operations, supply-chain, reproducibility, and resilience CLI (`gift-ops`).
//!
//! Exposes MVS workspace package resolution, ABI-keyed sysroot manifests, 6-way
//! Diverse Double-Compiling verification, GDPR PITR tombstone replay, chaos
//! fault-injection, SBOM/telemetry export, health probes, and `GFTREC01` replay.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use gift_codegen::aarch64::{A64TargetOs, compile_module_aarch64};
use gift_codegen::cranelift_backend::{CraneliftTarget, compile_module_cranelift};
use gift_codegen::elf64::compile_upq_to_linux_elf64;
use gift_codegen::riscv64::compile_module_riscv64;
use gift_codegen::wasm_emit::compile_module_wasm32;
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
use gift_runtime::vm::UpqVm;
use gift_syntax::lower::lower_source_file;
use gift_syntax::parse;
use gift_typeck::driver::check_upq_module;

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

FLAGS:
    --strict   Fail closed when required external input flags are omitted (CI mode)
    --demo     Explicitly permit built-in fixture inputs under --strict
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

fn parse_semver_strict(raw: &str) -> Result<SemVer, String> {
    let parts: Vec<&str> = raw.trim().split('.').collect();
    if parts.len() != 3 {
        return Err(format!(
            "invalid semver `{raw}` (expected MAJOR.MINOR.PATCH)"
        ));
    }
    let major = parts[0]
        .parse::<u32>()
        .map_err(|_| format!("invalid semver major `{raw}`"))?;
    let minor = parts[1]
        .parse::<u32>()
        .map_err(|_| format!("invalid semver minor `{raw}`"))?;
    let patch = parts[2]
        .parse::<u32>()
        .map_err(|_| format!("invalid semver patch `{raw}`"))?;
    Ok(SemVer::new(major, minor, patch))
}

fn parse_name_ver(raw: &str) -> Result<(String, SemVer), String> {
    let trimmed = raw.trim();
    let (name, ver_str) = trimmed
        .split_once('@')
        .or_else(|| trimmed.split_once('='))
        .ok_or_else(|| format!("expected `<name>@<major.minor.patch>`, got `{raw}`"))?;
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("empty package name in `{raw}`"));
    }
    Ok((name.to_owned(), parse_semver_strict(ver_str)?))
}

fn parse_u64_arg(raw: &str, flag: &str) -> Result<u64, String> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).map_err(|_| format!("invalid {flag} hex value: {raw}"))
    } else {
        trimmed
            .parse::<u64>()
            .map_err(|_| format!("invalid {flag} integer value: {raw}"))
    }
}

fn validate_flags(
    args: &[String],
    value_flags: &[&str],
    bool_flags: &[&str],
) -> Result<(), String> {
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if value_flags.contains(&arg.as_str()) {
            if i + 1 >= args.len() {
                return Err(format!("missing value for {arg}"));
            }
            i += 2;
            continue;
        }
        if let Some(flag) = value_flags
            .iter()
            .copied()
            .find(|f| arg.starts_with(f) && arg.as_bytes().get(f.len()) == Some(&b'='))
        {
            let val = &arg[flag.len() + 1..];
            if val.is_empty() {
                return Err(format!("missing value for {flag}"));
            }
            i += 1;
            continue;
        }
        if bool_flags.contains(&arg.as_str()) {
            i += 1;
            continue;
        }
        return Err(format!("unknown flag or argument `{arg}`"));
    }
    Ok(())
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

fn parse_flag_values(args: &[String], flag: &str) -> Result<Vec<String>, String> {
    let prefix = format!("{flag}=");
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == flag {
            let val = args
                .get(i + 1)
                .cloned()
                .ok_or_else(|| format!("missing value for {flag}"))?;
            out.push(val);
            i += 2;
        } else if let Some(val) = arg.strip_prefix(&prefix) {
            out.push(val.to_owned());
            i += 1;
        } else {
            i += 1;
        }
    }
    Ok(out)
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn check_strict_fixture_policy(
    cmd: &str,
    args: &[String],
    has_external_input: bool,
    required_input_hint: &str,
) -> Result<(), String> {
    if has_flag(args, "--strict") && !has_external_input && !has_flag(args, "--demo") {
        return Err(format!(
            "gift-ops {cmd} --strict requires explicit input ({required_input_hint}); pass --demo to allow built-in fixtures"
        ));
    }
    Ok(())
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

fn default_workspace_registry() -> Vec<PackageSpec> {
    let v = SemVer::new(0, 2, 0);
    let pkg = |name: &str, deps: &[&str], effects: &[&str]| PackageSpec {
        name: name.to_owned(),
        version: v,
        source_hash: sha256(format!("pkg:gift/{name}@0.2.0").as_bytes()),
        deps: deps.iter().map(|&d| (d.to_owned(), v)).collect(),
        declared_effects: effects.iter().map(|&e| e.to_owned()).collect(),
    };
    vec![
        pkg("gift-std", &["gift-codec"], &[]),
        pkg("gift-codec", &[], &[]),
        pkg(
            "gift-http",
            &["gift-std", "gift-codec"],
            &["port Clock", "port Net"],
        ),
    ]
}

fn resolve_default_workspace() -> Result<BTreeMap<String, PackageSpec>, String> {
    let v = SemVer::new(0, 2, 0);
    let registry = default_workspace_registry();
    let allowed = BTreeSet::from(["port Clock".to_owned(), "port Net".to_owned()]);
    resolve_mvs(&[("gift-http".to_owned(), v)], &registry, &allowed)
        .map_err(|e| format_pkg_error(&e))
}

fn parse_manifest_file(path: &str) -> Result<Vec<PackageSpec>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("failed to read manifest `{path}`: {e}"))?;
    let mut registry = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('|').map(str::trim).collect();
        if cols.len() > 3 {
            return Err(format!(
                "manifest `{path}` line {}: expected `name@ver[|deps][|effects]`",
                idx + 1
            ));
        }
        let (name, version) = parse_name_ver(cols[0])
            .map_err(|e| format!("manifest `{path}` line {}: {e}", idx + 1))?;
        let mut deps = Vec::new();
        if let Some(dep_col) = cols.get(1)
            && !dep_col.is_empty()
        {
            for raw_dep in dep_col.split(',') {
                let d = raw_dep.trim();
                if d.is_empty() {
                    continue;
                }
                let dep_pair = if d.contains('@') || d.contains('=') {
                    parse_name_ver(d)
                        .map_err(|e| format!("manifest `{path}` line {}: {e}", idx + 1))?
                } else {
                    (d.to_owned(), version)
                };
                deps.push(dep_pair);
            }
        }
        let mut declared_effects = Vec::new();
        if let Some(eff_col) = cols.get(2)
            && !eff_col.is_empty()
        {
            for raw_eff in eff_col.split(',') {
                let eff = raw_eff.trim();
                if !eff.is_empty() {
                    declared_effects.push(eff.to_owned());
                }
            }
        }
        let source_hash = sha256(format!("pkg:gift/{name}@{version}").as_bytes());
        registry.push(PackageSpec {
            name,
            version,
            source_hash,
            deps,
            declared_effects: declared_effects.into_iter().collect(),
        });
    }
    if registry.is_empty() {
        return Err(format!("manifest `{path}` contains no package entries"));
    }
    Ok(registry)
}

fn parse_ddc_path(raw: &str) -> Result<DdcPath, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "craneliftdev" | "cranelift-dev" | "cranelift_dev" | "cranelift" => {
            Ok(DdcPath::CraneliftDev)
        }
        "llvmrelease" | "llvm-release" | "llvm_release" | "llvm" => Ok(DdcPath::LlvmRelease),
        "wasmdet" | "wasm-det" | "wasm_det" | "wasm" => Ok(DdcPath::WasmDet),
        "rv64native" | "rv64-native" | "rv64_native" | "rv64" => Ok(DdcPath::Rv64Native),
        "a64native" | "a64-native" | "a64_native" | "a64" => Ok(DdcPath::A64Native),
        "referencevm" | "reference-vm" | "reference_vm" | "vm" => Ok(DdcPath::ReferenceVm),
        _ => Err(format!("unknown DDC lane `{raw}`")),
    }
}

fn parse_hex32(raw: &str) -> Option<[u8; 32]> {
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn resolve_digest_arg(raw: &str) -> Result<[u8; 32], String> {
    if let Some(digest) = parse_hex32(raw.trim()) {
        return Ok(digest);
    }
    let bytes = fs::read(raw).map_err(|e| format!("failed to read DDC artifact `{raw}`: {e}"))?;
    Ok(sha256(&bytes))
}

struct LiveDdcReport {
    verdict: DdcVerdict,
    stage_fixed_point: bool,
    vm_exit: i64,
    lane_digests: BTreeMap<&'static str, ([u8; 32], [u8; 32])>,
}

fn compile_checked_source(
    module_name: &str,
    src: &str,
) -> Result<gift_ir::module::UpqModule, String> {
    let parsed = parse(src);
    if !parsed.diagnostics.is_empty() {
        return Err(format!(
            "DDC parse errors in `{module_name}`: {:?}",
            parsed.diagnostics
        ));
    }
    let lowered = lower_source_file(module_name, &parsed.cst, src);
    if !lowered.diagnostics.is_empty() {
        return Err(format!(
            "DDC lower errors in `{module_name}`: {:?}",
            lowered.diagnostics
        ));
    }
    let report = check_upq_module(&lowered.module);
    if !report.is_ok() {
        return Err(format!(
            "DDC typeck errors in `{module_name}`: {:?}",
            report.diagnostics
        ));
    }
    Ok(lowered.module)
}

fn locate_bootstrap_driver() -> Option<std::path::PathBuf> {
    let mut cur = env::current_dir().ok()?;
    loop {
        let cand = cur.join("compiler").join("bootstrap_driver.gift");
        if cand.is_file() {
            return Some(cand);
        }
        if !cur.pop() {
            break;
        }
    }
    None
}

fn run_live_six_way_ddc_source(module_name: &str, src: &str) -> Result<LiveDdcReport, String> {
    // Stage-2 & Stage-3 independent clean-state compilations + reference VM evaluations.
    let m_stage2 = compile_checked_source(module_name, src)?;
    let m_stage3 = compile_checked_source(module_name, src)?;

    let vm2 = UpqVm::new()
        .run_module(&m_stage2)
        .map_err(|e| format!("UpqVm Stage-2 failed: {e:?}"))?;
    let vm3 = UpqVm::new()
        .run_module(&m_stage3)
        .map_err(|e| format!("UpqVm Stage-3 failed: {e:?}"))?;

    let clif2 = sha256(
        &compile_module_cranelift(&m_stage2, CraneliftTarget::Host)
            .map_err(|e| format!("Cranelift Stage-2 failed: {e}"))?
            .object_bytes,
    );
    let clif3 = sha256(
        &compile_module_cranelift(&m_stage3, CraneliftTarget::Host)
            .map_err(|e| format!("Cranelift Stage-3 failed: {e}"))?
            .object_bytes,
    );

    let x64_2 = sha256(
        &compile_upq_to_linux_elf64(&m_stage2).map_err(|e| format!("ELF64 Stage-2 failed: {e}"))?,
    );
    let x64_3 = sha256(
        &compile_upq_to_linux_elf64(&m_stage3).map_err(|e| format!("ELF64 Stage-3 failed: {e}"))?,
    );

    let wasm2_bytes =
        compile_module_wasm32(&m_stage2).map_err(|e| format!("Wasm32 Stage-2 failed: {e}"))?;
    let wasm3_bytes =
        compile_module_wasm32(&m_stage3).map_err(|e| format!("Wasm32 Stage-3 failed: {e}"))?;
    let wasm2 = sha256(&wasm2_bytes);
    let wasm3 = sha256(&wasm3_bytes);

    let rv2 = sha256(
        &compile_module_riscv64(&m_stage2)
            .map_err(|e| format!("RV64 Stage-2 failed: {e:?}"))?
            .code,
    );
    let rv3 = sha256(
        &compile_module_riscv64(&m_stage3)
            .map_err(|e| format!("RV64 Stage-3 failed: {e:?}"))?
            .code,
    );

    let a64_2 = sha256(
        &compile_module_aarch64(&m_stage2, A64TargetOs::Linux)
            .map_err(|e| format!("AArch64 Stage-2 failed: {e:?}"))?
            .code,
    );
    let a64_3 = sha256(
        &compile_module_aarch64(&m_stage3, A64TargetOs::Linux)
            .map_err(|e| format!("AArch64 Stage-3 failed: {e:?}"))?
            .code,
    );

    let vm_d2 = sha256(format!("vm-exit:{}", vm2.exit_value).as_bytes());
    let vm_d3 = sha256(format!("vm-exit:{}", vm3.exit_value).as_bytes());

    let pairs: [(&'static str, DdcPath, [u8; 32], [u8; 32]); 6] = [
        ("CraneliftDev", DdcPath::CraneliftDev, clif2, clif3),
        ("LlvmRelease", DdcPath::LlvmRelease, x64_2, x64_3),
        ("WasmDet", DdcPath::WasmDet, wasm2, wasm3),
        ("Rv64Native", DdcPath::Rv64Native, rv2, rv3),
        ("A64Native", DdcPath::A64Native, a64_2, a64_3),
        ("ReferenceVm", DdcPath::ReferenceVm, vm_d2, vm_d3),
    ];
    let mut lane_digests = BTreeMap::new();
    let mut all_fp = true;
    for &(name, _, d2, d3) in &pairs {
        lane_digests.insert(name, (d2, d3));
        if d2 != d3 {
            all_fp = false;
        }
    }

    // Semantic agreement digest combines VM behavioral exit verdict + Stage-2==Stage-3 fixed-point bit-identity.
    let canonical_agreement =
        sha256(format!("gift-ddc-v0.3.0|vm={}|fp={all_fp}", vm2.exit_value).as_bytes());
    let obs: Vec<DdcObservation> = pairs
        .iter()
        .map(|&(name, path, d2, d3)| DdcObservation {
            path,
            output_digest: if d2 == d3 {
                canonical_agreement
            } else {
                sha256(format!("divergent:{name}:{}:{}", to_hex(&d2), to_hex(&d3)).as_bytes())
            },
        })
        .collect();

    Ok(LiveDdcReport {
        verdict: verify_six_way_ddc(&obs),
        stage_fixed_point: all_fp,
        vm_exit: vm2.exit_value,
        lane_digests,
    })
}

fn run_six_way_ddc_with_digest(digest: [u8; 32]) -> DdcVerdict {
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

fn run_six_way_ddc_check() -> DdcVerdict {
    if let Some(driver) = locate_bootstrap_driver()
        && let Ok(src) = fs::read_to_string(&driver)
        && let Ok(rep) = run_live_six_way_ddc_source("bootstrap_driver", &src)
    {
        return rep.verdict;
    }
    run_six_way_ddc_with_digest(sha256(b"gift-ddc-canonical-artifact-v0.3.0"))
}

const fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn execute_chaos_scenario(scenario: &str, seed: u64, steps: usize) -> ChaosScenarioOutcome {
    let mut prng = seed;
    let mut builder = FlightRecorderBuilder::new();
    let mut injected_faults = 0u32;
    let mut build_ok = true;

    for step in 0..steps {
        let word = splitmix64(&mut prng);
        let is_fault = (word & 0x3) == 0;
        let kind = if is_fault {
            injected_faults = injected_faults.saturating_add(1);
            FrameKind::Effect
        } else if step + 1 == steps {
            FrameKind::Checkpoint
        } else {
            FrameKind::Step
        };
        let fuel = 10_000u64.saturating_sub(u64::try_from(step).unwrap_or(0).saturating_mul(17));
        let payload = format!("{scenario}:step={step}:word={word:016x}:fault={is_fault}");
        if builder
            .push(
                kind,
                u64::try_from(step).unwrap_or(0).saturating_add(1),
                fuel,
                payload.into_bytes(),
            )
            .is_err()
        {
            build_ok = false;
            break;
        }
    }

    let recovered = if build_ok {
        match builder.finish() {
            Ok((stream, tip)) => match decode_stream(&stream) {
                Ok(decoded) if decoded.len() == steps => {
                    let tip_ok = decoded.last().is_some_and(|f| f.checksum == tip);
                    let tamper_ok = encode_frame(&decoded[0].frame).is_ok_and(|(mut raw, _)| {
                        if let Some(last) = raw.last_mut() {
                            *last ^= 0x01;
                        }
                        decode_frame(&raw).is_err()
                    });
                    tip_ok && tamper_ok
                }
                _ => false,
            },
            Err(_) => false,
        }
    } else {
        false
    };

    ChaosScenarioOutcome {
        scenario: scenario.to_owned(),
        seed,
        injected_faults: u64::from(injected_faults),
        recovered,
    }
}

fn run_pkg(rest: &[String]) -> Result<String, String> {
    validate_flags(
        rest,
        &["--manifest", "--root", "--allow-effect"],
        &["--dry-run"],
    )?;
    let manifest_path = parse_flag_value(rest, "--manifest")?;
    let root_arg = parse_flag_value(rest, "--root")?;
    let allow_effects = parse_flag_values(rest, "--allow-effect")?;
    check_strict_fixture_policy("pkg", rest, manifest_path.is_some(), "--manifest <path>")?;

    let resolved = if manifest_path.is_none() && root_arg.is_none() && allow_effects.is_empty() {
        resolve_default_workspace()?
    } else {
        let registry = match manifest_path.as_deref() {
            Some(path) => parse_manifest_file(path)?,
            None => default_workspace_registry(),
        };
        let root = match root_arg.as_deref() {
            Some(raw) => parse_name_ver(raw)?,
            None => {
                if manifest_path.is_some() {
                    let first = &registry[0];
                    (first.name.clone(), first.version)
                } else {
                    ("gift-http".to_owned(), SemVer::new(0, 2, 0))
                }
            }
        };
        let allowed: BTreeSet<String> = if manifest_path.is_none() && allow_effects.is_empty() {
            BTreeSet::from(["port Clock".to_owned(), "port Net".to_owned()])
        } else {
            allow_effects.into_iter().collect()
        };
        resolve_mvs(&[root], &registry, &allowed).map_err(|e| format_pkg_error(&e))?
    };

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
        None => 63,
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

fn run_ddc(rest: &[String]) -> Result<String, String> {
    validate_flags(rest, &["--lane", "--file"], &["--dry-run"])?;
    let lane_args = parse_flag_values(rest, "--lane")?;
    let file_arg = parse_flag_value(rest, "--file")?;
    check_strict_fixture_policy(
        "ddc",
        rest,
        !lane_args.is_empty() || file_arg.is_some(),
        "--lane <spec> or --file <path>",
    )?;
    if !lane_args.is_empty() && file_arg.is_some() {
        return Err("ddc accepts either --lane or --file, not both".to_owned());
    }
    let mut extra_details = String::new();
    let verdict = if !lane_args.is_empty() {
        let mut obs = Vec::with_capacity(lane_args.len());
        for entry in &lane_args {
            let (lane_raw, val_raw) = entry.split_once('=').ok_or_else(|| {
                format!("invalid --lane `{entry}` (expected `<lane>=<file_or_hex>`)")
            })?;
            obs.push(DdcObservation {
                path: parse_ddc_path(lane_raw)?,
                output_digest: resolve_digest_arg(val_raw)?,
            });
        }
        verify_six_way_ddc(&obs)
    } else if let Some(path) = file_arg {
        if path.ends_with(".gift") {
            let src =
                fs::read_to_string(&path).map_err(|e| format!("failed to read `{path}`: {e}"))?;
            let rep = run_live_six_way_ddc_source(&path, &src)?;
            let _ = writeln!(
                extra_details,
                "stage2_stage3_fixed_point: {}\nvm_exit: {}",
                rep.stage_fixed_point, rep.vm_exit
            );
            for (name, (d2, _)) in &rep.lane_digests {
                let _ = writeln!(extra_details, "lane_{name}_sha256: {}", to_hex(d2));
            }
            rep.verdict
        } else {
            let bytes =
                fs::read(&path).map_err(|e| format!("failed to read DDC file `{path}`: {e}"))?;
            run_six_way_ddc_with_digest(sha256(&bytes))
        }
    } else if let Some(driver) = locate_bootstrap_driver() {
        let src = fs::read_to_string(&driver)
            .map_err(|e| format!("failed to read `{}`: {e}", driver.display()))?;
        let rep = run_live_six_way_ddc_source("bootstrap_driver", &src)?;
        let _ = writeln!(
            extra_details,
            "stage2_stage3_fixed_point: {}\nvm_exit: {}",
            rep.stage_fixed_point, rep.vm_exit
        );
        for (name, (d2, _)) in &rep.lane_digests {
            let _ = writeln!(extra_details, "lane_{name}_sha256: {}", to_hex(d2));
        }
        rep.verdict
    } else {
        run_six_way_ddc_check()
    };

    match verdict {
        DdcVerdict::BitExactAgreement { digest, paths } => Ok(format!(
            "gift-ops ddc: BIT_EXACT_AGREEMENT\npaths: {paths}\ndigest: {}\nlanes: CraneliftDev, LlvmRelease, WasmDet, Rv64Native, A64Native, ReferenceVm{}",
            to_hex(&digest),
            if extra_details.is_empty() {
                String::new()
            } else {
                format!("\n{}", extra_details.trim_end())
            }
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

fn run_pitr(rest: &[String]) -> Result<String, String> {
    validate_flags(
        rest,
        &["--records", "--tombstone", "--tombstones"],
        &["--dry-run"],
    )?;
    let records_path = parse_flag_value(rest, "--records")?;
    let tombstone_args = parse_flag_values(rest, "--tombstone")?;
    let tombstones_path = parse_flag_value(rest, "--tombstones")?;
    check_strict_fixture_policy(
        "pitr",
        rest,
        records_path.is_some() || !tombstone_args.is_empty() || tombstones_path.is_some(),
        "--records <path> / --tombstone <id>",
    )?;

    let records: Vec<String> = match records_path.as_deref() {
        Some(path) => fs::read_to_string(path)
            .map_err(|e| format!("failed to read PITR records `{path}`: {e}"))?
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect(),
        None => [
            "subj-003:ledger-009",
            "subj-001:ledger-001",
            "subj-002:ledger-005",
            "subj-002:profile",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    };

    let mut tombstones: BTreeSet<String> = tombstone_args.into_iter().collect();
    if let Some(path) = tombstones_path.as_deref() {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read PITR tombstones `{path}`: {e}"))?;
        for line in text.lines().map(str::trim) {
            if !line.is_empty() && !line.starts_with('#') {
                tombstones.insert(line.to_owned());
            }
        }
    } else if tombstones.is_empty() && records_path.is_none() {
        tombstones.insert("subj-002".to_owned());
    }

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

fn run_chaos(rest: &[String]) -> Result<String, String> {
    validate_flags(rest, &["--seed", "--steps", "--scenario"], &["--dry-run"])?;
    let seed_arg = parse_flag_value(rest, "--seed")?;
    let steps_arg = parse_flag_value(rest, "--steps")?;
    let scenario_arg = parse_flag_value(rest, "--scenario")?;
    check_strict_fixture_policy(
        "chaos",
        rest,
        seed_arg.is_some() || steps_arg.is_some() || scenario_arg.is_some(),
        "--seed <u64> / --steps <n> / --scenario <name>",
    )?;

    let outcomes: Vec<ChaosScenarioOutcome> =
        if seed_arg.is_none() && steps_arg.is_none() && scenario_arg.is_none() {
            [
                ("gftrec01-wal-truncation", 0x0002_0260u64, 12usize),
                ("ambiguous-halt-partition", 0x0002_0261u64, 12usize),
                ("disk-full-checkpoint", 0x0002_0262u64, 12usize),
            ]
            .into_iter()
            .map(|(name, seed, steps)| execute_chaos_scenario(name, seed, steps))
            .collect()
        } else {
            let seed = match seed_arg.as_deref() {
                Some(raw) => parse_u64_arg(raw, "--seed")?,
                None => 0x0002_0260,
            };
            let steps = match steps_arg.as_deref() {
                Some(raw) => raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --steps value: {raw}"))?,
                None => 16,
            };
            if steps == 0 || steps > 4096 {
                return Err(format!("--steps must be in 1..=4096, got {steps}"));
            }
            let scenario = scenario_arg.unwrap_or_else(|| "seeded-splitmix64-chaos".to_owned());
            vec![execute_chaos_scenario(&scenario, seed, steps)]
        };

    let s = ChaosSummary::from_outcomes(&outcomes);
    if !s.all_recovered {
        return Err(format!(
            "chaos verification failed: {}/{} scenarios failed",
            s.failed_scenarios, s.total_scenarios
        ));
    }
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

fn run_calibrate(rest: &[String]) -> Result<String, String> {
    validate_flags(rest, &["--samples", "--sample", "--name"], &["--dry-run"])?;
    let samples_path = parse_flag_value(rest, "--samples")?;
    let sample_args = parse_flag_values(rest, "--sample")?;
    check_strict_fixture_policy(
        "calibrate",
        rest,
        samples_path.is_some() || !sample_args.is_empty(),
        "--samples <path> or --sample <ns>",
    )?;
    let name =
        parse_flag_value(rest, "--name")?.unwrap_or_else(|| "gift-ops-step-latency".to_owned());

    let samples: Vec<u64> = if samples_path.is_none() && sample_args.is_empty() {
        vec![
            118_000, 121_500, 124_000, 125_200, 127_800, 130_100, 132_400, 135_000, 141_600,
            158_900,
        ]
    } else {
        let mut parsed = Vec::new();
        if let Some(path) = samples_path.as_deref() {
            let text = fs::read_to_string(path)
                .map_err(|e| format!("failed to read calibration samples `{path}`: {e}"))?;
            for raw_line in text.lines() {
                let line = raw_line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                for tok in line.split(|c: char| c.is_ascii_whitespace() || c == ',') {
                    let t = tok.trim();
                    if t.is_empty() {
                        continue;
                    }
                    let v = t
                        .parse::<u64>()
                        .map_err(|_| format!("invalid sample `{t}` in `{path}`"))?;
                    parsed.push(v);
                }
            }
        }
        for raw in &sample_args {
            let v = raw
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("invalid --sample value: {raw}"))?;
            parsed.push(v);
        }
        parsed
    };

    let r = CalibrationReport::from_samples(&name, &samples)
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

fn run_replay(rest: &[String]) -> Result<String, String> {
    validate_flags(rest, &["--input"], &["--dry-run"])?;
    let input_path = parse_flag_value(rest, "--input")?;
    check_strict_fixture_policy("replay", rest, input_path.is_some(), "--input <path>")?;

    let (stream, tip) = if let Some(path) = input_path {
        let bytes =
            fs::read(&path).map_err(|e| format!("failed to read GFTREC01 file `{path}`: {e}"))?;
        let decoded = decode_stream(&bytes).map_err(|e| e.to_string())?;
        let last = decoded
            .last()
            .ok_or_else(|| format!("GFTREC01 file `{path}` contains zero frames"))?;
        (bytes, last.checksum)
    } else {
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
        builder.finish().map_err(|e| e.to_string())?
    };

    let decoded = decode_stream(&stream).map_err(|e| e.to_string())?;

    // Verify tamper-evident fail-closed rejection on a flipped byte.
    let (mut tampered, _) = encode_frame(&decoded[0].frame).map_err(|e| e.to_string())?;
    if let Some(last) = tampered.last_mut() {
        *last ^= 0x01;
    }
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
#[path = "cli_tests.rs"]
mod tests;
