// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! Ecosystem operations CLI command handlers for `gift-cli` (lifting, fast dev builds,
//! doc-testing, edition migration, AI skeletons, mutation gating, and workspace ejection):
//! - [`cmd_lift`]: Legacy Rust/SQL/OpenAPI/Protobuf -> ADR-074 Gift skeleton lifter (#35)
//! - [`cmd_dev_fast`]: `<50ms` Cranelift + mold/lld + prebuilt sysroot profile emitter (#39)
//! - [`cmd_test_doc`]: Executable `///` & Markdown fenced `gift` doc-test extractor (#48)
//! - [`cmd_fix_edition`]: Idempotent lossless CST multi-edition migrator (#47)
//! - [`cmd_ai_skeleton`]: Token-bounded AI symbol/contract skeleton summarizer (#50)
//! - [`cmd_mutation_gate`]: TCB targeted mutation testing gate evaluator (#43)
//! - [`cmd_eject_workspace`]: Three-zone acyclic ejectable Rust 2024 workspace emitter

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ERR_MUTATION_GATE_FAILED: &str = "E-MUTATION-GATE-FAILED";

use crate::cli_envelope::{CliDiagnosticEntry, GiftCliJsonEnvelope, GiftExitCode};
use gift_v1_frontend::evolution_doctest_unicode::{
    DocTestOrigin, GiftEdition, extract_doctest_blocks, generate_ai_symbol_skeleton,
    migrate_source_lossless,
};
use gift_v1_frontend::fast_build_monorepo::{
    CodegenBackend, DEFAULT_DEV_FAST_LATENCY_MS, DevFastProfile, FastLinker, HostOs,
    compute_sysroot_abi_descriptor, emit_dev_fast_cargo_config, select_fast_linker,
};
use gift_v1_frontend::interop_lifter_shadow::{LiftOptions, LiftSourceKind, lift_to_gift_skeleton};
use gift_v1_frontend::mutation_diff_jepsen::{
    MutantRecord, MutationTargetSpec, evaluate_mutation_gate,
};
use gift_v1_frontend::rust0_workspace_emitter::{
    EjectableWorkspaceSpec, emit_ejectable_3zone_workspace,
};
use serde::Serialize;

fn emit_json_envelope<T: Serialize>(
    command: &str,
    ok: bool,
    value: &T,
    diagnostics: Vec<CliDiagnosticEntry>,
) -> i32 {
    let envelope = if ok {
        GiftCliJsonEnvelope::ok_json(command, value)
    } else {
        GiftCliJsonEnvelope::err_json(command, value, diagnostics)
    };
    match envelope.to_pretty_json() {
        Ok(rendered) => {
            println!("{rendered}");
            if ok {
                GiftExitCode::Ok.as_i32()
            } else {
                GiftExitCode::Failure.as_i32()
            }
        }
        Err(err) => {
            eprintln!("E-CLI-JSON: {err}");
            GiftExitCode::UsageOrIo.as_i32()
        }
    }
}

fn find_executable_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn probe_available_linkers_from_path() -> BTreeSet<FastLinker> {
    let mut available = BTreeSet::new();
    if find_executable_in_path(&["mold", "mold.exe"]).is_some() {
        available.insert(FastLinker::Mold);
    }
    if find_executable_in_path(&["ld.lld", "lld", "lld.exe"]).is_some() {
        available.insert(FastLinker::Lld);
    }
    if find_executable_in_path(&["ld_prime", "ld-prime"]).is_some() {
        available.insert(FastLinker::LdPrime);
    }
    if find_executable_in_path(&["lld-link", "lld-link.exe"]).is_some() {
        available.insert(FastLinker::LldLink);
    }
    if find_executable_in_path(&["ld", "ld.exe"]).is_some() {
        available.insert(FastLinker::SystemLd);
    }
    available
}

fn probe_rustc_version() -> String {
    if let Ok(explicit) = env::var("RUSTC_VERSION") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if let Some(rustc_bin) = find_executable_in_path(&["rustc", "rustc.exe"])
        && let Ok(output) = Command::new(&rustc_bin).arg("--version").output()
        && output.status.success()
        && let Ok(text) = String::from_utf8(output.stdout)
    {
        let first_line = text.lines().next().unwrap_or("").trim();
        if !first_line.is_empty() {
            return first_line.to_owned();
        }
    }
    if let Ok(tc) = env::var("RUSTUP_TOOLCHAIN") {
        let trimmed = tc.trim();
        if !trimmed.is_empty() {
            return format!("rustc-toolchain-{trimmed}");
        }
    }
    String::from("rustc-unprobed")
}

fn detect_default_host_os() -> HostOs {
    if cfg!(target_os = "macos") {
        HostOs::MacOs
    } else if cfg!(target_os = "windows") {
        HostOs::Windows
    } else {
        HostOs::Linux
    }
}

fn default_target_triple_for_os(host_os: HostOs) -> &'static str {
    match host_os {
        HostOs::Linux => "x86_64-unknown-linux-gnu",
        HostOs::MacOs => "aarch64-apple-darwin",
        HostOs::Windows => "x86_64-pc-windows-msvc",
    }
}

/// `giftc lift --from <rust|sql|openapi|proto> --module <name> <input_path>` (#35)
pub fn cmd_lift(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: giftc lift --from <rust|sql|openapi|proto> [--module <name>] <file>");
        return GiftExitCode::UsageOrIo.as_i32();
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("Usage: giftc lift --from <rust|sql|openapi|proto> [--module <name>] <file>");
        return GiftExitCode::Ok.as_i32();
    }
    let mut from_kind = LiftSourceKind::RustStruct;
    let mut module_name = String::from("lifted_module");
    let mut input_path: Option<String> = None;
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "--from" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-LIFT-ARGS: missing value after `--from`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                from_kind = match val.as_str() {
                    "rust" => LiftSourceKind::RustStruct,
                    "sql" => LiftSourceKind::SqlDdl,
                    "openapi" => LiftSourceKind::OpenApiJson,
                    "proto" => LiftSourceKind::Protobuf,
                    other => {
                        eprintln!("E-LIFT-FORMAT: unsupported source kind `{other}`");
                        return GiftExitCode::UsageOrIo.as_i32();
                    }
                };
                i += 2;
            }
            "--module" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-LIFT-ARGS: missing value after `--module`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                module_name = val.clone();
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("E-LIFT-ARGS: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            other => {
                if input_path.is_some() {
                    eprintln!("E-LIFT-ARGS: unexpected extra argument `{other}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                input_path = Some(other.to_owned());
                i += 1;
            }
        }
    }
    let Some(path) = input_path else {
        eprintln!("E-LIFT-ARGS: missing input file path");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    let Ok(src) = fs::read_to_string(&path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    let opts = LiftOptions {
        module_name,
        emit_port_contract: true,
        wrap_sensitive_as_secret: true,
    };
    match lift_to_gift_skeleton(from_kind, &src, &opts) {
        Ok(skeleton) => {
            println!("{}", skeleton.gift_source);
            GiftExitCode::Ok.as_i32()
        }
        Err(err) => {
            eprintln!("E-LIFT-FAILED: {err:?}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

/// `giftc dev-fast [--os <linux|macos|windows>] [--target <triple>] [--rustc-version <ver>]` (#39)
pub fn cmd_dev_fast(args: &[String]) -> i32 {
    let mut host_os = detect_default_host_os();
    let mut target_triple: Option<String> = None;
    let mut rustc_version_override: Option<String> = None;
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: giftc dev-fast [--os <linux|macos|windows>] [--target <triple>] [--rustc-version <ver>]"
                );
                return GiftExitCode::Ok.as_i32();
            }
            "--os" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-DEV-FAST-ARGS: missing value after `--os`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                host_os = match val.as_str() {
                    "linux" => HostOs::Linux,
                    "macos" => HostOs::MacOs,
                    "windows" => HostOs::Windows,
                    other => {
                        eprintln!(
                            "E-DEV-FAST-ARGS: unsupported `--os` value `{other}` (expected linux, macos, or windows)"
                        );
                        return GiftExitCode::UsageOrIo.as_i32();
                    }
                };
                i += 2;
            }
            "--target" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-DEV-FAST-ARGS: missing value after `--target`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                target_triple = Some(val.clone());
                i += 2;
            }
            "--rustc-version" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-DEV-FAST-ARGS: missing value after `--rustc-version`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                rustc_version_override = Some(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("E-DEV-FAST-ARGS: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            pos => {
                eprintln!("E-DEV-FAST-ARGS: unexpected positional argument `{pos}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
        }
    }

    let resolved_target =
        target_triple.unwrap_or_else(|| default_target_triple_for_os(host_os).to_owned());
    let available = probe_available_linkers_from_path();
    let linker = select_fast_linker(host_os, &available);
    let rustc_version = rustc_version_override.unwrap_or_else(probe_rustc_version);
    let rustflags: Vec<String> = Vec::new();
    let precompiled_rlibs = BTreeSet::from([String::from("core_m0"), String::from("gift_std")]);
    let sysroot_abi = match compute_sysroot_abi_descriptor(
        &rustc_version,
        &resolved_target,
        "dev-fast",
        &rustflags,
        "gift-v11.0-sysroot-lock",
        &precompiled_rlibs,
    ) {
        Ok(desc) => desc,
        Err(err) => {
            eprintln!("E-DEV-FAST-SYSROOT: {err}");
            return GiftExitCode::Failure.as_i32();
        }
    };
    let profile = DevFastProfile {
        host_os,
        target_triple: resolved_target,
        linker,
        backend: CodegenBackend::Cranelift,
        split_debuginfo_unpacked: matches!(host_os, HostOs::MacOs),
        codegen_units: 16,
        dep_opt_level: 1,
        strict_repro_isolated: true,
        target_latency_ms: DEFAULT_DEV_FAST_LATENCY_MS,
        sysroot_abi,
    };
    match emit_dev_fast_cargo_config(&profile) {
        Ok(cfg) => emit_json_envelope("dev-fast", true, &cfg, Vec::new()),
        Err(err) => {
            eprintln!("E-DEV-FAST: {err:?}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

/// `giftc test-doc <file.gift|file.md>` (#48)
pub fn cmd_test_doc(args: &[String]) -> i32 {
    let path = match args {
        [] => {
            eprintln!("Usage: giftc test-doc <file.gift|file.md>");
            return GiftExitCode::UsageOrIo.as_i32();
        }
        [arg] if arg == "-h" || arg == "--help" => {
            println!("Usage: giftc test-doc <file.gift|file.md>");
            return GiftExitCode::Ok.as_i32();
        }
        [arg] if !arg.starts_with('-') => arg,
        _ => {
            eprintln!("E-DOCTEST-ARGS: expected a single <file.gift|file.md> argument");
            return GiftExitCode::UsageOrIo.as_i32();
        }
    };
    let Ok(src) = fs::read_to_string(path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    let origin = if path.ends_with(".md") {
        DocTestOrigin::MarkdownFile
    } else {
        DocTestOrigin::DocComment
    };
    match extract_doctest_blocks(&src, origin) {
        Ok(blocks) => emit_json_envelope("test-doc", true, &blocks, Vec::new()),
        Err(err) => {
            eprintln!("E-DOCTEST-EXTRACT: {err:?}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

/// `giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>` (#47)
pub fn cmd_fix_edition(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>");
        return GiftExitCode::UsageOrIo.as_i32();
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("Usage: giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>");
        return GiftExitCode::Ok.as_i32();
    }
    let mut from_ed = GiftEdition::E2026;
    let mut to_ed = GiftEdition::E2029;
    let mut file_path: Option<String> = None;
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "--from" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-EDITION-ARGS: missing value after `--from`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                let Some(ed) = GiftEdition::parse_edition(val) else {
                    eprintln!("E-EDITION-ARGS: unsupported edition `{val}` after `--from`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                from_ed = ed;
                i += 2;
            }
            "--to" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-EDITION-ARGS: missing value after `--to`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                let Some(ed) = GiftEdition::parse_edition(val) else {
                    eprintln!("E-EDITION-ARGS: unsupported edition `{val}` after `--to`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                to_ed = ed;
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("E-EDITION-ARGS: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            other => {
                if file_path.is_some() {
                    eprintln!("E-EDITION-ARGS: unexpected extra argument `{other}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                file_path = Some(other.to_owned());
                i += 1;
            }
        }
    }
    let Some(path) = file_path else {
        eprintln!("E-EDITION-ARGS: missing <file.gift>");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    let Ok(src) = fs::read_to_string(&path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    match migrate_source_lossless(&src, from_ed, to_ed, None) {
        Ok(report) => emit_json_envelope("fix-edition", true, &report, Vec::new()),
        Err(err) => {
            eprintln!("E-EDITION-MIGRATE: {err:?}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

/// `giftc ai-skeleton [--max-tokens <N>] <file.gift>` (#50)
pub fn cmd_ai_skeleton(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: giftc ai-skeleton [--max-tokens <N>] <file.gift>");
        return GiftExitCode::UsageOrIo.as_i32();
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("Usage: giftc ai-skeleton [--max-tokens <N>] <file.gift>");
        return GiftExitCode::Ok.as_i32();
    }
    let mut max_tokens: usize = 512;
    let mut file_path: Option<String> = None;
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "--max-tokens" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-SKELETON-ARGS: missing integer value after `--max-tokens`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                match val.parse::<usize>() {
                    Ok(n) if n > 0 => max_tokens = n,
                    _ => {
                        eprintln!("E-SKELETON-ARGS: invalid `--max-tokens` value `{val}`");
                        return GiftExitCode::UsageOrIo.as_i32();
                    }
                }
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("E-SKELETON-ARGS: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            other => {
                if file_path.is_some() {
                    eprintln!("E-SKELETON-ARGS: unexpected extra argument `{other}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                file_path = Some(other.to_owned());
                i += 1;
            }
        }
    }
    let Some(path) = file_path else {
        eprintln!("E-SKELETON-ARGS: missing <file.gift>");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    let Ok(src) = fs::read_to_string(&path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return GiftExitCode::UsageOrIo.as_i32();
    };
    let summary = generate_ai_symbol_skeleton(&src, max_tokens);
    emit_json_envelope("ai-skeleton", true, &summary, Vec::new())
}

#[derive(Serialize)]
struct MutationPolicyOutput<'a> {
    mode: &'static str,
    policy: &'a MutationTargetSpec,
}

/// `giftc mutation-gate <mutants.json> [--spec <spec.json>] [--print-policy]` (#43)
pub fn cmd_mutation_gate(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "Usage: giftc mutation-gate <mutants.json> [--records <mutants.json>] [--spec <spec.json>] [--print-policy]"
        );
        return GiftExitCode::Ok.as_i32();
    }

    let mut records_path: Option<String> = None;
    let mut spec_path: Option<String> = None;
    let mut print_policy = false;
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "--print-policy" => {
                print_policy = true;
                i += 1;
            }
            "--records" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-MUTATION-ARGS: missing path after `--records`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                records_path = Some(val.clone());
                i += 2;
            }
            "--spec" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-MUTATION-ARGS: missing path after `--spec`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                spec_path = Some(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("E-MUTATION-ARGS: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            other => {
                if records_path.is_some() {
                    eprintln!("E-MUTATION-ARGS: unexpected extra argument `{other}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                records_path = Some(other.to_owned());
                i += 1;
            }
        }
    }

    let spec = if let Some(path) = spec_path.as_deref() {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("E-IO-READ: failed to read `{path}`: {err}");
                return GiftExitCode::UsageOrIo.as_i32();
            }
        };
        match serde_json::from_str::<MutationTargetSpec>(&raw) {
            Ok(parsed) => parsed,
            Err(err) => {
                eprintln!("E-MUTATION-SPEC: invalid MutationTargetSpec JSON `{path}`: {err}");
                return GiftExitCode::Failure.as_i32();
            }
        }
    } else {
        MutationTargetSpec::tcb_default()
    };

    if print_policy {
        if records_path.is_some() {
            eprintln!("E-MUTATION-ARGS: `--print-policy` cannot be combined with a records file");
            return GiftExitCode::UsageOrIo.as_i32();
        }
        let payload = MutationPolicyOutput {
            mode: "policy_only",
            policy: &spec,
        };
        return emit_json_envelope("mutation-gate", true, &payload, Vec::new());
    }

    let Some(path) = records_path else {
        eprintln!(
            "E-MUTATION-ARGS: missing <mutants.json> input (pass `--print-policy` to inspect the TCB policy only)"
        );
        return GiftExitCode::UsageOrIo.as_i32();
    };

    let raw_records = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{path}`: {err}");
            return GiftExitCode::UsageOrIo.as_i32();
        }
    };
    let records: Vec<MutantRecord> = match serde_json::from_str(&raw_records) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("E-MUTATION-JSON: invalid mutant records JSON `{path}`: {err}");
            return GiftExitCode::Failure.as_i32();
        }
    };

    let report = evaluate_mutation_gate(&spec, &records);
    let diags: Vec<CliDiagnosticEntry> = report
        .failure_reasons
        .iter()
        .map(|reason| CliDiagnosticEntry::new(ERR_MUTATION_GATE_FAILED, "error", reason.clone()))
        .collect();
    emit_json_envelope("mutation-gate", report.gate_passed, &report, diags)
}

#[derive(Serialize)]
struct EjectWorkspaceSummary {
    project_name: String,
    out_dir: Option<String>,
    file_count: usize,
    total_bytes: usize,
    crate_dag_verified: bool,
    zone_a_zero_deps: bool,
    files: Vec<String>,
}

#[derive(Serialize)]
struct EjectedSourceSummary {
    file_count: usize,
    files: Vec<String>,
}

fn eject_source_workspace(source: &str, out: &str, library_only: bool) -> i32 {
    use gift_v1_frontend::three_zone_rust0::{
        EntrypointDescriptor, ProjectionTopology, TargetProfile,
    };

    match crate::cmd_build_unified_with_options(
        Path::new(source),
        Path::new(out),
        ProjectionTopology::ThreeZoneWorkspace,
        TargetProfile::Native,
        library_only.then_some(EntrypointDescriptor::LibraryOnly),
    ) {
        Ok(files) => {
            let summary = EjectedSourceSummary {
                file_count: files.len(),
                files,
            };
            emit_json_envelope("eject-workspace", true, &summary, Vec::new())
        }
        Err(err) => {
            eprintln!("E-EJECT-WORKSPACE: {err}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

/// `giftc eject-workspace [--name <project>] [--effect <name>]... [--out <dir>]`
/// Projects checked Gift source when called with `--source <file> --out <dir> [--lib]`.
pub fn cmd_eject_workspace(args: &[String]) -> i32 {
    let mut project_name = String::from("gift_ejected_app");
    let mut explicit_project_name = false;
    let mut active_effects: BTreeSet<String> = BTreeSet::new();
    let mut out_dir: Option<String> = None;
    let mut source = None;
    let mut library_only = false;
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: giftc eject-workspace --source <file> --out <dir> [--lib]\n       giftc eject-workspace [--name <project>] [--effect <name>]... [--out <dir>]"
                );
                return GiftExitCode::Ok.as_i32();
            }
            "--name" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-EJECT-ARGS: missing value after `--name`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                project_name = val.clone();
                explicit_project_name = true;
                i += 2;
            }
            "--source" => {
                let Some(val) = args.get(i + 1).filter(|val| !val.starts_with("--")) else {
                    eprintln!("E-EJECT-ARGS: missing value after `--source`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                if source.replace(val.as_str()).is_some() {
                    eprintln!("E-EJECT-ARGS: `--source` may be specified only once");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                i += 2;
            }
            "--effect" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-EJECT-ARGS: missing value after `--effect`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                active_effects.insert(val.clone());
                i += 2;
            }
            "--out" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("E-EJECT-ARGS: missing value after `--out`");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                out_dir = Some(val.clone());
                i += 2;
            }
            "--lib" => {
                library_only = true;
                i += 1;
            }
            flag if flag.starts_with('-') => {
                eprintln!("E-EJECT-ARGS: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            other => {
                project_name = other.to_owned();
                explicit_project_name = true;
                i += 1;
            }
        }
    }

    if let Some(source) = source {
        if explicit_project_name || !active_effects.is_empty() {
            eprintln!("E-EJECT-ARGS: `--source` derives the package and effects from its input");
            return GiftExitCode::UsageOrIo.as_i32();
        }
        let Some(out) = out_dir.as_deref() else {
            eprintln!("E-EJECT-ARGS: `--source` requires `--out`");
            return GiftExitCode::UsageOrIo.as_i32();
        };
        return eject_source_workspace(source, out, library_only);
    }
    if library_only {
        eprintln!("E-EJECT-ARGS: `--lib` requires `--source`");
        return GiftExitCode::UsageOrIo.as_i32();
    }

    let mut spec = EjectableWorkspaceSpec::minimal_template(project_name.clone());
    spec.active_effects = active_effects;

    let workspace = match emit_ejectable_3zone_workspace(&spec) {
        Ok(ws) => ws,
        Err(err) => {
            eprintln!("E-EJECT-WORKSPACE: {err}");
            return GiftExitCode::Failure.as_i32();
        }
    };

    if let Some(dir) = out_dir.as_deref() {
        let root = Path::new(dir);
        for (rel_path, content) in &workspace.files {
            let full_path = root.join(rel_path);
            if let Some(parent) = full_path.parent()
                && let Err(err) = fs::create_dir_all(parent)
            {
                eprintln!("E-IO-MKDIR: failed to create `{}`: {err}", parent.display());
                return GiftExitCode::UsageOrIo.as_i32();
            }
            if let Err(err) = fs::write(&full_path, content) {
                eprintln!(
                    "E-IO-WRITE: failed to write `{}`: {err}",
                    full_path.display()
                );
                return GiftExitCode::UsageOrIo.as_i32();
            }
        }
    }

    let summary = EjectWorkspaceSummary {
        project_name,
        out_dir,
        file_count: workspace.file_count(),
        total_bytes: workspace.total_bytes(),
        crate_dag_verified: workspace.crate_dag_verified,
        zone_a_zero_deps: workspace.zone_a_zero_deps,
        files: workspace.files.keys().cloned().collect(),
    };
    emit_json_envelope("eject-workspace", true, &summary, Vec::new())
}
