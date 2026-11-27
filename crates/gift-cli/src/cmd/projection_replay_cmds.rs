// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

//! Composition root generation, multi-target codegen, deterministic trace replay,
//! and engineering atlas projection CLI command handlers for `gift-cli`:
//! - [`cmd_compose_root`]: `gift_ops::composition_root_gen` (`gift.toml` -> `.gift-build/Cargo.toml` + `src/host_bind.rs`)
//! - [`cmd_emit_targets`]: `gift_v1_frontend::p1_multitarget_codegen` (`#![no_std]`, Wasm `.wit`, TS/Py/Go SDK)
//! - [`cmd_replay`]: `gift_runtime_ledger::gftrec01_replay` (deterministic `GFTREC01` trace rewind & replay)
//! - [`cmd_p1_atlas`]: `gift_v1_frontend::p1_diagram_bridge::project_p1_source_to_engineering_atlas` (24 diagrams + HTML Atlas)

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gift_ops::composition_root_gen::{
    GiftManifest, PortBinding, RequiredPort, TargetProfile,
    generate_hidden_cargo_workspace, verify_port_coherence,
};
use gift_runtime_ledger::gftrec01_replay::{GftRec01Trace, TimeTravelReplayer};
use gift_v1_frontend::p1_canonical::P1CanonicalFrontend;
use gift_v1_frontend::p1_diagram_bridge::project_p1_source_to_engineering_atlas;
use gift_v1_frontend::p1_multitarget_codegen::{
    emit_p1_nostd_embedded, emit_p1_polyglot_sdks, emit_p1_wasm_wit_component,
};
use gift_v1_frontend::p1_proof_erasure_layout::build_p1_proof_erasure_and_layout;
use gift_v1_frontend::spine_stage5_verify::P1VerificationCertificate;
use serde::Serialize;

const DEFAULT_MANIFEST_PATH: &str = "gift.toml";
const DEFAULT_COMPOSE_OUT_DIR: &str = ".gift-build";

fn emit_json<T: Serialize>(value: &T) -> i32 {
    match serde_json::to_string_pretty(value) {
        Ok(rendered) => {
            println!("{rendered}");
            0
        }
        Err(err) => {
            eprintln!("E-CLI-JSON: failed to serialize command output: {err}");
            1
        }
    }
}

fn read_p1_input(
    cmd_name: &str,
    inline_src: Option<String>,
    file_path: Option<PathBuf>,
) -> Result<(String, String), i32> {
    if let Some(src) = inline_src {
        return Ok(("inline_p1".to_owned(), src));
    }
    let Some(path) = file_path else {
        eprintln!("{cmd_name}: missing <file.gift> or --inline <source>");
        return Err(2);
    };
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("p1_module")
        .to_owned();
    match fs::read_to_string(&path) {
        Ok(content) => Ok((stem, content)),
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
            Err(2)
        }
    }
}

fn write_artifact_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "E-IO-MKDIR: failed to create directory `{}`: {err}",
                parent.display()
            )
        })?;
    }
    fs::write(path, content)
        .map_err(|err| format!("E-IO-WRITE: failed to write `{}`: {err}", path.display()))
}

// ============================================================================
// 1. cmd_compose_root
// ============================================================================

#[derive(Debug, Serialize)]
struct ComposeRootSummary {
    ok: bool,
    manifest_path: String,
    package_name: String,
    version: String,
    profile: String,
    out_dir: String,
    cargo_toml_path: String,
    host_bind_path: String,
    cargo_toml_bytes: usize,
    host_bind_bytes: usize,
    resolved_dependencies: usize,
    content_blake3: String,
    errors: Vec<String>,
}

fn parse_target_profile(raw: &str) -> Result<TargetProfile, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "server" => Ok(TargetProfile::Server),
        "wasm" => Ok(TargetProfile::Wasm),
        "embedded" | "no_std" | "nostd" => Ok(TargetProfile::Embedded),
        "dst" => Ok(TargetProfile::Dst),
        other => Err(format!(
            "unsupported profile `{other}` (expected server|wasm|embedded|dst)"
        )),
    }
}

fn strip_toml_quotes(val: &str) -> String {
    let trimmed = val.trim();
    if let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        return inner.to_owned();
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return inner.to_owned();
    }
    trimmed.to_owned()
}

/// Parses a `gift.toml` (or JSON-encoded `GiftManifest`) into `(GiftManifest, Vec<RequiredPort>)`.
fn parse_gift_manifest_file(
    raw: &str,
    profile_override: Option<TargetProfile>,
) -> Result<(GiftManifest, Vec<RequiredPort>), String> {
    if raw.trim_start().starts_with('{') {
        let mut manifest: GiftManifest = serde_json::from_str(raw)
            .map_err(|err| format!("E-MANIFEST-JSON: failed to parse manifest JSON: {err}"))?;
        if let Some(profile) = profile_override {
            manifest.profile = profile;
        }
        let required: Vec<RequiredPort> = manifest
            .bindings
            .values()
            .map(|b| RequiredPort::new(b.port_name.clone(), b.capability.clone(), b.zone))
            .collect();
        return Ok((manifest, required));
    }

    let mut package_name = String::new();
    let mut version = "0.1.0".to_owned();
    let mut profile = TargetProfile::Server;
    let mut section = String::new();
    let mut port_caps: BTreeMap<String, String> = BTreeMap::new();

    for raw_line in raw.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_owned();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = strip_toml_quotes(v);
        match section.as_str() {
            "package" | "" => match key {
                "name" | "package_name" => package_name = val,
                "version" => version = val,
                "profile" => profile = parse_target_profile(&val)?,
                _ => {}
            },
            "ports" | "bindings" => {
                port_caps.insert(key.to_owned(), val);
            }
            _ => {}
        }
    }

    if let Some(override_profile) = profile_override {
        profile = override_profile;
    }
    if package_name.is_empty() {
        package_name = "gift-app".to_owned();
    }

    let mut manifest = GiftManifest::new(package_name, version, profile);
    let mut required_ports = Vec::new();
    for (port_name, capability) in port_caps {
        let Some(binding) = PortBinding::for_port_from_default(&port_name, &capability) else {
            return Err(format!(
                "E-MANIFEST-WHEEL: unknown default capability `{capability}` for port `{port_name}`"
            ));
        };
        let zone = binding.zone;
        manifest.bind_port(port_name.clone(), binding);
        required_ports.push(RequiredPort::new(port_name, capability, zone));
    }

    Ok((manifest, required_ports))
}

/// Validates `gift.toml` via `gift_ops::composition_root_gen` and emits
/// `.gift-build/Cargo.toml` + `src/host_bind.rs`.
pub fn cmd_compose_root(args: &[String]) -> i32 {
    let mut json = false;
    let mut manifest_path: Option<PathBuf> = None;
    let mut out_dir = PathBuf::from(DEFAULT_COMPOSE_OUT_DIR);
    let mut profile_override: Option<TargetProfile> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc compose-root [<gift.toml>] [--manifest <gift.toml>] [--profile server|wasm|embedded|dst] [--out <dir> | -o <dir>] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--manifest" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("compose-root: missing path after --manifest");
                    return 2;
                };
                manifest_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--profile" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("compose-root: missing value after --profile");
                    return 2;
                };
                match parse_target_profile(val) {
                    Ok(p) => profile_override = Some(p),
                    Err(err) => {
                        eprintln!("compose-root: {err}");
                        return 2;
                    }
                }
                i += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("compose-root: missing directory after `{}`", args[i]);
                    return 2;
                };
                out_dir = PathBuf::from(val);
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("compose-root: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if manifest_path.is_some() {
                    eprintln!("compose-root: unexpected extra argument `{pos}`");
                    return 2;
                }
                manifest_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let manifest_file = manifest_path.unwrap_or_else(|| PathBuf::from(DEFAULT_MANIFEST_PATH));
    let raw_manifest = match fs::read_to_string(&manifest_file) {
        Ok(content) => content,
        Err(err) => {
            eprintln!(
                "E-IO-READ: failed to read `{}`: {err}",
                manifest_file.display()
            );
            return 2;
        }
    };

    let (manifest, required_ports) = match parse_gift_manifest_file(&raw_manifest, profile_override)
    {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    if let Err(errs) = verify_port_coherence(&manifest, &required_ports) {
        let rendered: Vec<String> = errs.iter().map(|e| format!("{e}")).collect();
        let summary = ComposeRootSummary {
            ok: false,
            manifest_path: manifest_file.display().to_string(),
            package_name: manifest.package_name.clone(),
            version: manifest.version.clone(),
            profile: manifest.profile.as_str().to_owned(),
            out_dir: out_dir.display().to_string(),
            cargo_toml_path: out_dir.join("Cargo.toml").display().to_string(),
            host_bind_path: out_dir.join("src/host_bind.rs").display().to_string(),
            cargo_toml_bytes: 0,
            host_bind_bytes: 0,
            resolved_dependencies: 0,
            content_blake3: String::new(),
            errors: rendered,
        };
        if json {
            let _ = emit_json(&summary);
        } else {
            for err in &summary.errors {
                eprintln!("E-COMPOSE-COHERENCE: {err}");
            }
        }
        return 1;
    }

    let generated = match generate_hidden_cargo_workspace(&manifest, &required_ports) {
        Ok(out) => out,
        Err(errs) => {
            for err in errs {
                eprintln!("E-COMPOSE-GEN: {err}");
            }
            return 1;
        }
    };

    let cargo_toml_path = out_dir.join("Cargo.toml");
    let host_bind_path = out_dir.join("src").join("host_bind.rs");

    if let Err(err) = write_artifact_file(&cargo_toml_path, &generated.cargo_toml) {
        eprintln!("{err}");
        return 2;
    }
    if let Err(err) = write_artifact_file(&host_bind_path, &generated.host_bind_rs) {
        eprintln!("{err}");
        return 2;
    }

    let summary = ComposeRootSummary {
        ok: true,
        manifest_path: manifest_file.display().to_string(),
        package_name: manifest.package_name,
        version: manifest.version,
        profile: generated.profile.as_str().to_owned(),
        out_dir: out_dir.display().to_string(),
        cargo_toml_path: cargo_toml_path.display().to_string(),
        host_bind_path: host_bind_path.display().to_string(),
        cargo_toml_bytes: generated.cargo_toml.len(),
        host_bind_bytes: generated.host_bind_rs.len(),
        resolved_dependencies: generated.resolved_dependencies.len(),
        content_blake3: generated.content_blake3,
        errors: Vec::new(),
    };

    if json {
        return emit_json(&summary);
    }

    println!(
        "compose-root ok: pkg={}@{} profile={} deps={} cargo_toml={}B host_bind={}B blake3={}",
        summary.package_name,
        summary.version,
        summary.profile,
        summary.resolved_dependencies,
        summary.cargo_toml_bytes,
        summary.host_bind_bytes,
        summary.content_blake3
    );
    0
}

// ============================================================================
// 2. cmd_emit_targets
// ============================================================================

#[derive(Debug, Serialize)]
struct EmitTargetsSummary {
    ok: bool,
    module: String,
    out_dir: Option<String>,
    fits_stack_budget: bool,
    estimated_stack_bytes: usize,
    stack_budget_bytes: usize,
    wit_package: String,
    wit_world: String,
    schema_fingerprint: String,
    no_std_bytes: usize,
    wasm_wit_bytes: usize,
    wasm_glue_bytes: usize,
    ts_sdk_bytes: usize,
    py_sdk_bytes: usize,
    go_sdk_bytes: usize,
    written_files: Vec<String>,
}

/// Emits `#![no_std]`, Wasm `.wit`, and TypeScript/Python/Go SDK artifacts in one pass
/// via `gift_v1_frontend::p1_multitarget_codegen`.
pub fn cmd_emit_targets(args: &[String]) -> i32 {
    let mut json = false;
    let mut inline_src: Option<String> = None;
    let mut file_path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc emit-targets <file.gift> [--out <dir> | -o <dir>] [--json] | giftc emit-targets --inline <source> [--out <dir> | -o <dir>] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--inline" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("emit-targets: missing source string after --inline");
                    return 2;
                };
                inline_src = Some(val.clone());
                i += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("emit-targets: missing directory after `{}`", args[i]);
                    return 2;
                };
                out_dir = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("emit-targets: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if file_path.is_some() {
                    eprintln!("emit-targets: unexpected extra argument `{pos}`");
                    return 2;
                }
                file_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let (module_name, source) = match read_p1_input("emit-targets", inline_src, file_path) {
        Ok(pair) => pair,
        Err(code) => return code,
    };

    let frontend = P1CanonicalFrontend::new();
    let check_report = match frontend.check_p1_end_to_end(&module_name, &source) {
        Ok(r) => r,
        Err(errs) => {
            for err in errs {
                eprintln!("E-EMIT-TARGETS-CHECK: {err}");
            }
            return 1;
        }
    };
    let program = match frontend.lower_p1_program(&source) {
        Ok(prog) => prog,
        Err(errs) => {
            for err in errs {
                eprintln!("E-EMIT-TARGETS-LOWER: {err}");
            }
            return 1;
        }
    };

    let cert = P1VerificationCertificate {
        always_obligations: 0,
        keep_obligations: 0,
        never_obligations: 0,
        check_obligations: 0,
        by_evidence_links: 0,
        wall2_gfc1_tag: check_report.wall2_tag,
        verified: true,
    };
    let plan = build_p1_proof_erasure_and_layout(&program, &cert);
    let no_std = emit_p1_nostd_embedded(&module_name, &program, &plan);
    let wasm_wit = emit_p1_wasm_wit_component(&module_name, &program);
    let sdks = emit_p1_polyglot_sdks(&module_name, &program);

    let mut written_files = Vec::new();
    if let Some(dir) = &out_dir {
        let outputs = [
            (dir.join("no_std/lib.rs"), no_std.rust_source.as_str()),
            (dir.join("wasm/world.wit"), wasm_wit.wit_source.as_str()),
            (dir.join("wasm/host_glue.rs"), wasm_wit.rust_host_glue.as_str()),
            (dir.join("sdk/client.ts"), sdks.typescript_ts.as_str()),
            (dir.join("sdk/client.py"), sdks.python_py.as_str()),
            (dir.join("sdk/client.go"), sdks.go_go.as_str()),
        ];
        for (target_path, content) in outputs {
            if let Err(err) = write_artifact_file(&target_path, content) {
                eprintln!("{err}");
                return 2;
            }
            written_files.push(target_path.display().to_string());
        }
    }

    let ok = no_std.fits_stack_budget;
    let summary = EmitTargetsSummary {
        ok,
        module: no_std.module_name,
        out_dir: out_dir.map(|d| d.display().to_string()),
        fits_stack_budget: no_std.fits_stack_budget,
        estimated_stack_bytes: no_std.estimated_stack_bytes,
        stack_budget_bytes: no_std.stack_budget_bytes,
        wit_package: wasm_wit.wit_package,
        wit_world: wasm_wit.wit_world,
        schema_fingerprint: format!("0x{:016x}", sdks.schema_fingerprint),
        no_std_bytes: no_std.rust_source.len(),
        wasm_wit_bytes: wasm_wit.wit_source.len(),
        wasm_glue_bytes: wasm_wit.rust_host_glue.len(),
        ts_sdk_bytes: sdks.typescript_ts.len(),
        py_sdk_bytes: sdks.python_py.len(),
        go_sdk_bytes: sdks.go_go.len(),
        written_files,
    };

    if json {
        let code = emit_json(&summary);
        if code != 0 {
            return code;
        }
    } else {
        println!(
            "emit-targets {}: module={} stack={}/{}B wit={} no_std={}B wit_src={}B ts={}B py={}B go={}B fp={} written={}",
            if summary.ok { "ok" } else { "failed" },
            summary.module,
            summary.estimated_stack_bytes,
            summary.stack_budget_bytes,
            summary.wit_world,
            summary.no_std_bytes,
            summary.wasm_wit_bytes,
            summary.ts_sdk_bytes,
            summary.py_sdk_bytes,
            summary.go_sdk_bytes,
            summary.schema_fingerprint,
            summary.written_files.len()
        );
    }

    if summary.ok { 0 } else { 1 }
}

// ============================================================================
// 3. cmd_replay
// ============================================================================

#[derive(Debug, Serialize)]
struct ReplaySummary {
    ok: bool,
    trace_path: String,
    seed: u64,
    total_frames: usize,
    cursor: usize,
    logical_clock: u64,
    completed_calls: u64,
    reproduced_faults: usize,
    state_digest_sha256: String,
    state_digest_fnv1a: String,
    rewind_verified: bool,
    digest_verified: bool,
    detail: Option<String>,
}

/// Loads and deterministically rewinds/replays a `GFTREC01` production trace
/// via `gift_runtime_ledger::gftrec01_replay`.
pub fn cmd_replay(args: &[String]) -> i32 {
    let mut json = false;
    let mut trace_path: Option<PathBuf> = None;
    let mut seek_seq: Option<u64> = None;
    let mut until_fault = false;
    let mut expected_digest: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc replay <trace.gftrec01.json> [--seek <seq>] [--until-fault] [--verify-digest <sha256_hex>] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--until-fault" => {
                until_fault = true;
                i += 1;
            }
            "--seek" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("replay: missing sequence number after --seek");
                    return 2;
                };
                match val.parse::<u64>() {
                    Ok(seq) => seek_seq = Some(seq),
                    Err(err) => {
                        eprintln!("replay: invalid --seek `{val}`: {err}");
                        return 2;
                    }
                }
                i += 2;
            }
            "--verify-digest" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("replay: missing SHA-256 hex digest after --verify-digest");
                    return 2;
                };
                expected_digest = Some(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("replay: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if trace_path.is_some() {
                    eprintln!("replay: unexpected extra argument `{pos}`");
                    return 2;
                }
                trace_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let Some(path) = trace_path else {
        eprintln!("replay: missing <trace.gftrec01.json> path");
        return 2;
    };

    let raw = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
            return 2;
        }
    };

    let trace = match GftRec01Trace::from_deterministic_json_verified(&raw) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("E-GFTREC01-DECODE: {err}");
            return 1;
        }
    };

    let seed = trace.seed;
    let mut replayer = match TimeTravelReplayer::new(trace) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("E-GFTREC01-INIT: {err}");
            return 1;
        }
    };

    if let Some(seq) = seek_seq {
        if let Err(err) = replayer.seek(seq) {
            eprintln!("E-GFTREC01-SEEK: {err}");
            return 1;
        }
    } else if until_fault {
        let _ = replayer.run_until_fault();
    } else {
        while replayer.step_forward().is_some() {}
    }

    // Verify deterministic rewind/recompute parity at current cursor.
    let target_cursor = replayer.cursor();
    let forward_snap = replayer.current_state().clone();
    let recomputed = replayer.recompute_state_from_scratch(target_cursor);
    let rewind_verified = forward_snap.state_digest_sha256 == recomputed.state_digest_sha256
        && forward_snap.state_digest_fnv1a == recomputed.state_digest_fnv1a;

    let (digest_verified, mut detail) = match &expected_digest {
        Some(expected) if !expected.eq_ignore_ascii_case(&forward_snap.state_digest_sha256) => (
            false,
            Some(format!(
                "digest mismatch: expected `{expected}`, actual `{}`",
                forward_snap.state_digest_sha256
            )),
        ),
        _ => (true, None),
    };

    if !rewind_verified && detail.is_none() {
        detail = Some("deterministic rewind recomputation diverged from forward state".to_owned());
    }

    let ok = rewind_verified && digest_verified;
    let summary = ReplaySummary {
        ok,
        trace_path: path.display().to_string(),
        seed,
        total_frames: replayer.total_frames(),
        cursor: forward_snap.cursor,
        logical_clock: forward_snap.logical_clock,
        completed_calls: forward_snap.completed_calls,
        reproduced_faults: forward_snap.reproduced_faults.len(),
        state_digest_sha256: forward_snap.state_digest_sha256,
        state_digest_fnv1a: format!("0x{:016x}", forward_snap.state_digest_fnv1a),
        rewind_verified,
        digest_verified,
        detail,
    };

    if json {
        let code = emit_json(&summary);
        if code != 0 {
            return code;
        }
    } else {
        println!(
            "replay {}: trace={} seed={} cursor={}/{} clock={} completed={} faults={} rewind_ok={} sha256={}",
            if summary.ok { "ok" } else { "failed" },
            summary.trace_path,
            summary.seed,
            summary.cursor,
            summary.total_frames,
            summary.logical_clock,
            summary.completed_calls,
            summary.reproduced_faults,
            summary.rewind_verified,
            summary.state_digest_sha256
        );
        if let Some(msg) = &summary.detail {
            eprintln!("replay detail: {msg}");
        }
    }

    if summary.ok { 0 } else { 1 }
}

// ============================================================================
// 4. cmd_p1_atlas
// ============================================================================

#[derive(Debug, Serialize)]
struct P1AtlasSummary {
    ok: bool,
    module: String,
    p1_core_diagrams: usize,
    total_cards: usize,
    zone_a_items: usize,
    zone_b_items: usize,
    zone_c_items: usize,
    html_bytes: usize,
    index_json_bytes: usize,
    out_dir: Option<String>,
    written_files: Vec<String>,
}

/// Projects P-1 `.gift` source into all 24 engineering diagrams and a self-contained
/// HTML5 Engineering Atlas via `project_p1_source_to_engineering_atlas`.
pub fn cmd_p1_atlas(args: &[String]) -> i32 {
    let mut json = false;
    let mut inline_src: Option<String> = None;
    let mut file_path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc p1-atlas <file.gift> [--out <dir> | -o <dir>] [--json] | giftc p1-atlas --inline <source> [--out <dir> | -o <dir>] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--inline" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("p1-atlas: missing source string after --inline");
                    return 2;
                };
                inline_src = Some(val.clone());
                i += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("p1-atlas: missing directory after `{}`", args[i]);
                    return 2;
                };
                out_dir = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("p1-atlas: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if file_path.is_some() {
                    eprintln!("p1-atlas: unexpected extra argument `{pos}`");
                    return 2;
                }
                file_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let (module_name, source) = match read_p1_input("p1-atlas", inline_src, file_path) {
        Ok(pair) => pair,
        Err(code) => return code,
    };

    let atlas = match project_p1_source_to_engineering_atlas(&module_name, &source) {
        Ok(a) => a,
        Err(errs) => {
            for err in errs {
                eprintln!("E-P1-ATLAS: {err}");
            }
            return 1;
        }
    };

    let mut written_files = Vec::new();
    if let Some(dir) = &out_dir {
        let html_path = dir.join("index.html");
        if let Err(err) = write_artifact_file(&html_path, &atlas.html_atlas) {
            eprintln!("{err}");
            return 2;
        }
        written_files.push(html_path.display().to_string());

        let index_path = dir.join("atlas_index.json");
        if let Err(err) = write_artifact_file(&index_path, &atlas.json_index) {
            eprintln!("{err}");
            return 2;
        }
        written_files.push(index_path.display().to_string());

        for card in &atlas.cards {
            let svg_path = dir.join("svg").join(format!("{}.svg", card.id));
            if let Err(err) = write_artifact_file(&svg_path, &card.svg) {
                eprintln!("{err}");
                return 2;
            }
            written_files.push(svg_path.display().to_string());
        }
    }

    let summary = P1AtlasSummary {
        ok: true,
        module: atlas.module_name,
        p1_core_diagrams: atlas.p1_core_cards.len(),
        total_cards: atlas.cards.len(),
        zone_a_items: atlas.zone_summary.zone_a_items.len(),
        zone_b_items: atlas.zone_summary.zone_b_items.len(),
        zone_c_items: atlas.zone_summary.zone_c_items.len(),
        html_bytes: atlas.html_atlas.len(),
        index_json_bytes: atlas.json_index.len(),
        out_dir: out_dir.map(|d| d.display().to_string()),
        written_files,
    };

    if json {
        return emit_json(&summary);
    }

    println!(
        "p1-atlas ok: module={} core={} total_cards={} zones(A={},B={},C={}) html={}B index_json={}B written={}",
        summary.module,
        summary.p1_core_diagrams,
        summary.total_cards,
        summary.zone_a_items,
        summary.zone_b_items,
        summary.zone_c_items,
        summary.html_bytes,
        summary.index_json_bytes,
        summary.written_files.len()
    );
    0
}
