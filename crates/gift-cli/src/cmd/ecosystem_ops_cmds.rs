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
use std::fs;
use std::path::Path;

use gift_v1_frontend::p1_evolution_doctest_unicode::{
    DocTestOrigin, GiftEdition, extract_doctest_blocks, generate_ai_symbol_skeleton,
    migrate_source_lossless,
};
use gift_v1_frontend::p1_fast_build_monorepo::{
    CodegenBackend, DEFAULT_DEV_FAST_LATENCY_MS, DevFastProfile, FastLinker, HostOs,
    compute_sysroot_abi_descriptor, emit_dev_fast_cargo_config, select_fast_linker,
};
use gift_v1_frontend::p1_interop_lifter_shadow::{
    LiftOptions, LiftSourceKind, lift_to_gift_skeleton,
};
use gift_v1_frontend::p1_mutation_diff_jepsen::{
    MutationTargetSpec, evaluate_mutation_gate,
};
use gift_v1_frontend::p1_rust0_workspace_emitter::{
    EjectableWorkspaceSpec, emit_ejectable_3zone_workspace,
};
use serde::Serialize;

fn emit_json_line<T: Serialize>(value: &T) -> i32 {
    match serde_json::to_string_pretty(value) {
        Ok(rendered) => {
            println!("{rendered}");
            0
        }
        Err(err) => {
            eprintln!("E-CLI-JSON: {err}");
            1
        }
    }
}

/// `giftc lift --from <rust|sql|openapi|proto> --module <name> <input_path>` (#35)
pub fn cmd_lift(args: &[String]) -> i32 {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        println!("Usage: giftc lift --from <rust|sql|openapi|proto> [--module <name>] <file>");
        return 0;
    }
    let mut from_kind = LiftSourceKind::RustStruct;
    let mut module_name = String::from("lifted_module");
    let mut input_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--from" if i + 1 < args.len() => {
                from_kind = match args[i + 1].as_str() {
                    "rust" => LiftSourceKind::RustStruct,
                    "sql" => LiftSourceKind::SqlDdl,
                    "openapi" => LiftSourceKind::OpenApiJson,
                    "proto" => LiftSourceKind::Protobuf,
                    other => {
                        eprintln!("E-LIFT-FORMAT: unsupported source kind `{other}`");
                        return 2;
                    }
                };
                i += 2;
            }
            "--module" if i + 1 < args.len() => {
                module_name = args[i + 1].clone();
                i += 2;
            }
            other => {
                input_path = Some(other.to_owned());
                i += 1;
            }
        }
    }
    let Some(path) = input_path else {
        eprintln!("E-LIFT-ARGS: missing input file path");
        return 2;
    };
    let Ok(src) = fs::read_to_string(&path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return 1;
    };
    let opts = LiftOptions {
        module_name,
        emit_port_contract: true,
        wrap_sensitive_as_secret: true,
    };
    match lift_to_gift_skeleton(from_kind, &src, &opts) {
        Ok(skeleton) => {
            println!("{}", skeleton.gift_source);
            0
        }
        Err(err) => {
            eprintln!("E-LIFT-FAILED: {err:?}");
            1
        }
    }
}

/// `giftc dev-fast [--os <linux|macos|windows>] [--target <triple>]` (#39)
pub fn cmd_dev_fast(args: &[String]) -> i32 {
    let mut host_os = HostOs::Linux;
    let mut target_triple = String::from("x86_64-unknown-linux-gnu");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("Usage: giftc dev-fast [--os <linux|macos|windows>] [--target <triple>]");
                return 0;
            }
            "--os" if i + 1 < args.len() => {
                host_os = match args[i + 1].as_str() {
                    "linux" => HostOs::Linux,
                    "macos" => HostOs::MacOs,
                    "windows" => HostOs::Windows,
                    _ => HostOs::Linux,
                };
                i += 2;
            }
            "--target" if i + 1 < args.len() => {
                target_triple = args[i + 1].clone();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let available = BTreeSet::from([
        FastLinker::Mold,
        FastLinker::Lld,
        FastLinker::LdPrime,
        FastLinker::LldLink,
    ]);
    let linker = select_fast_linker(host_os, &available);
    let rustflags: Vec<String> = Vec::new();
    let precompiled_rlibs = BTreeSet::from([
        String::from("core_m0"),
        String::from("gift_std"),
    ]);
    let sysroot_abi = match compute_sysroot_abi_descriptor(
        "rustc-1.85.0",
        &target_triple,
        "dev-fast",
        &rustflags,
        "gift-v11.0-sysroot-lock",
        &precompiled_rlibs,
    ) {
        Ok(desc) => desc,
        Err(err) => {
            eprintln!("E-DEV-FAST-SYSROOT: {err}");
            return 1;
        }
    };
    let profile = DevFastProfile {
        host_os,
        target_triple,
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
        Ok(cfg) => emit_json_line(&cfg),
        Err(err) => {
            eprintln!("E-DEV-FAST: {err:?}");
            1
        }
    }
}

/// `giftc test-doc <file.gift|file.md>` (#48)
pub fn cmd_test_doc(args: &[String]) -> i32 {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        println!("Usage: giftc test-doc <file.gift|file.md>");
        return 0;
    }
    let path = &args[0];
    let Ok(src) = fs::read_to_string(path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return 1;
    };
    let origin = if path.ends_with(".md") {
        DocTestOrigin::MarkdownFile
    } else {
        DocTestOrigin::DocComment
    };
    match extract_doctest_blocks(&src, origin) {
        Ok(blocks) => emit_json_line(&blocks),
        Err(err) => {
            eprintln!("E-DOCTEST-EXTRACT: {err:?}");
            1
        }
    }
}

/// `giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>` (#47)
pub fn cmd_fix_edition(args: &[String]) -> i32 {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        println!("Usage: giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>");
        return 0;
    }
    let mut from_ed = GiftEdition::E2026;
    let mut to_ed = GiftEdition::E2029;
    let mut file_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--from" if i + 1 < args.len() => {
                if let Some(ed) = GiftEdition::parse_edition(&args[i + 1]) {
                    from_ed = ed;
                }
                i += 2;
            }
            "--to" if i + 1 < args.len() => {
                if let Some(ed) = GiftEdition::parse_edition(&args[i + 1]) {
                    to_ed = ed;
                }
                i += 2;
            }
            other => {
                file_path = Some(other.to_owned());
                i += 1;
            }
        }
    }
    let Some(path) = file_path else {
        eprintln!("E-EDITION-ARGS: missing <file.gift>");
        return 2;
    };
    let Ok(src) = fs::read_to_string(&path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return 1;
    };
    match migrate_source_lossless(&src, from_ed, to_ed, None) {
        Ok(report) => emit_json_line(&report),
        Err(err) => {
            eprintln!("E-EDITION-MIGRATE: {err:?}");
            1
        }
    }
}

/// `giftc ai-skeleton [--max-tokens <N>] <file.gift>` (#50)
pub fn cmd_ai_skeleton(args: &[String]) -> i32 {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        println!("Usage: giftc ai-skeleton [--max-tokens <N>] <file.gift>");
        return 0;
    }
    let mut max_tokens: usize = 512;
    let mut file_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--max-tokens" if i + 1 < args.len() => {
                if let Ok(n) = args[i + 1].parse::<usize>() {
                    max_tokens = n;
                }
                i += 2;
            }
            other => {
                file_path = Some(other.to_owned());
                i += 1;
            }
        }
    }
    let Some(path) = file_path else {
        eprintln!("E-SKELETON-ARGS: missing <file.gift>");
        return 2;
    };
    let Ok(src) = fs::read_to_string(&path) else {
        eprintln!("E-IO-READ: failed to read `{path}`");
        return 1;
    };
    let summary = generate_ai_symbol_skeleton(&src, max_tokens);
    emit_json_line(&summary)
}

/// `giftc mutation-gate` (#43): prints TCB targeted mutation spec & evaluates empty baseline
pub fn cmd_mutation_gate(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("-h")
        || args.first().map(String::as_str) == Some("--help")
    {
        println!("Usage: giftc mutation-gate  # Emit TCB mutation target policy (85% kill-rate floor)");
        return 0;
    }
    let spec = MutationTargetSpec::tcb_default();
    let _ = evaluate_mutation_gate(&spec, &[]);
    emit_json_line(&spec)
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

/// `giftc eject-workspace [--name <project>] [--effect <name>]... [--out <dir>]`
pub fn cmd_eject_workspace(args: &[String]) -> i32 {
    let mut project_name = String::from("gift_ejected_app");
    let mut active_effects: BTreeSet<String> = BTreeSet::new();
    let mut out_dir: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: giftc eject-workspace [--name <project>] [--effect <name>]... [--out <dir>]"
                );
                return 0;
            }
            "--name" if i + 1 < args.len() => {
                project_name = args[i + 1].clone();
                i += 2;
            }
            "--effect" if i + 1 < args.len() => {
                active_effects.insert(args[i + 1].clone());
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out_dir = Some(args[i + 1].clone());
                i += 2;
            }
            other if !other.starts_with('-') => {
                project_name = other.to_owned();
                i += 1;
            }
            _ => i += 1,
        }
    }

    let mut spec = EjectableWorkspaceSpec::minimal_template(project_name.clone());
    spec.active_effects = active_effects;

    let workspace = match emit_ejectable_3zone_workspace(&spec) {
        Ok(ws) => ws,
        Err(err) => {
            eprintln!("E-EJECT-WORKSPACE: {err}");
            return 1;
        }
    };

    if let Some(dir) = out_dir.as_deref() {
        let root = Path::new(dir);
        for (rel_path, content) in &workspace.files {
            let full_path = root.join(rel_path);
            if let Some(parent) = full_path.parent() {
                if let Err(err) = fs::create_dir_all(parent) {
                    eprintln!("E-IO-MKDIR: failed to create `{}`: {err}", parent.display());
                    return 1;
                }
            }
            if let Err(err) = fs::write(&full_path, content) {
                eprintln!("E-IO-WRITE: failed to write `{}`: {err}", full_path.display());
                return 1;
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
    emit_json_line(&summary)
}
