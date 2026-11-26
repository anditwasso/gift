#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `giftc`: Unified Pure Unified Gift v1.0 compiler, verifier, formatter, doc generator,
//! DST runner, workspace manager, engineering graph projector, Phase D quality auditor,
//! multi-target emitter, and JSON-RPC 2.0 LSP CLI.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

// @spec(SPEC-M5)
use gift_cli::{
    DEFAULT_FUEL, GIFTC_VERSION, cmd_bindgen, cmd_build, cmd_build_legacy, cmd_build_workspace,
    cmd_check, cmd_check_deep, cmd_check_legacy, cmd_doc, cmd_docs_sync, cmd_doctor, cmd_fmt,
    cmd_fmt_legacy, cmd_project, cmd_repro, cmd_run, cmd_run_legacy, cmd_test_dst,
    cmd_test_dst_legacy, cmd_verify_gfc1, cmd_workspace, lsp_v1_server,
};
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;

const HELP_TEXT: &str = "\
giftc 0.1.0 (Pure Unified Gift v1.0)

USAGE:
    giftc <COMMAND> [OPTIONS]

COMMANDS:
    check <file.gift> [--json] [--legacy-ir]      Check Unified Gift (or demoted legacy IR with --legacy-ir)
    run <file.gift> [--fuel <N>] [--legacy-ir]  Compile main() to gift-vm bytecode and run under fuel
    build <file.gift> [--out <dir>] [--legacy-ir] Lower Gift to a #![forbid(unsafe_code)] Rust-0 crate
    verify <proof.gfc1.json>                    Verify a GFC1 v2 proof DAG with the Wall 2 kernel
    doctor                                      Run live self-checks across all core Gift crates
    fmt <file.gift> [--check] [--legacy-ir]     Format a Gift file canonically with comment preservation
    doc <file.gift> [--out <dir> | -o <dir>]    Generate deterministic Markdown + HTML API docs
    test <file.gift> [--seeds <N>] [--legacy-ir] Run deterministic simulation testing (DST) suite
    workspace <gift.toml>                       Validate multi-package workspace & offline lockfile
    workspace <check|build|run> <paths...> [--entry <fn>] [--out <dir>]
                                                Compile/build/run multi-file .gift workspace spine
    repro <dir> [--epoch <N>]                   Emit deterministic reproducible build attestation
    project <file-or-dir> [--out <dir> | -o <d>] Project all engineering graphs (Mermaid/DOT/JSON/HTML)
    bindgen <file-or-dir> [--out <dir> | -o <d>] Generate polyglot SDK bindings
    docs-sync [--verify-ssot] [<repo_root>]      Sync/verify SSOT BLAKE3 lock, llms.txt & status table
    docs-sync <dir> --out <dir> | -o <dir>     Synchronize ISO 42010 project engineering docs
    spine <check|build|run> <file.gift>         Run 6-stage single-spine compiler pipeline
    fuzz [--cases <N>] [--seed <S>] [--ergonomic] [--constitution] [--master] [--repro <S>]
                                                Run combinatorial 3-way fuzzer, master suite, repro, or 65-code audit
    audit <file.gift> [--strict]                Audit emitted Rust-0 quality score & Wall 2 proof erasure
    multitarget <file.gift> [--out <dir>]       Emit Wasm WIT, Zero-WASI policy, no_std & polyglot contracts
    dst <file.gift> [--seeds <N>] [--steps <M>] Run Wall 2 static proof + multi-seed design DST verifier
    hygiene <dir_or_files...> [--entry <fn>] [--out <dir>]
                                                Prune dead code, sanitize unused locals & audit zero #[allow]
    self-host                                   Run flagship self-host suite across all 6 compiler stages
    perf [--iterations <N>]                     Run live 1M-step zero-alloc Rust-0 performance benchmark
    nostd-check <file_or_dir...>                Verify live rustc Rust-0 & #![no_std] 16 KiB stack budget
    cross-crate [<file.gift> | --batch <N>] [--entry <fn>]
                                                Verify 3-engine cross-crate closure (gift-vm == spine_vm == rustc -O3)
    bitwidth <file.gift>                        Synthesize N-ary tight Rust bitwidths & compile live with rustc
    pareto                                      Run proof-level Pareto dominance checks
    lsp                                         Start JSON-RPC 2.0 stdio Language Server

FLAGS:
    -V, --version                               Print version information and exit
    -h, --help                                  Print this help message and exit";

fn write_stdout_line(text: &str) -> Result<(), ExitCode> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}").map_err(|_| ExitCode::from(2))
}

fn write_stderr_line(text: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{text}");
}

fn dispatch(args: &[String]) -> ExitCode {
    let Some(first) = args.first().map(String::as_str) else {
        write_stderr_line(HELP_TEXT);
        return ExitCode::from(2);
    };

    match first {
        "-h" | "--help" | "help" => match write_stdout_line(HELP_TEXT) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        "-V" | "--version" | "version" => match write_stdout_line(GIFTC_VERSION) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        "check" => handle_check(&args[1..]),
        "run" => handle_run(&args[1..]),
        "build" => handle_build(&args[1..]),
        "verify" => handle_verify(&args[1..]),
        "doctor" => handle_doctor(&args[1..]),
        "fmt" => handle_fmt(&args[1..]),
        "doc" => handle_doc(&args[1..]),
        "test" => handle_test(&args[1..]),
        "workspace" => handle_workspace(&args[1..]),
        "repro" => handle_repro(&args[1..]),
        "project" => handle_project(&args[1..]),
        "bindgen" => handle_bindgen(&args[1..]),
        "docs-sync" => handle_docs_sync(&args[1..]),
        "spine" => handle_spine(&args[1..]),
        "fuzz" => handle_fuzz(&args[1..]),
        "audit" => handle_audit(&args[1..]),
        "multitarget" => handle_multitarget(&args[1..]),
        "dst" => handle_dst(&args[1..]),
        "hygiene" => handle_hygiene(&args[1..]),
        "self-host" => handle_self_host(&args[1..]),
        "perf" => handle_perf(&args[1..]),
        "nostd-check" => handle_nostd_check(&args[1..]),
        "cross-crate" => handle_cross_crate(&args[1..]),
        "bitwidth" => handle_bitwidth(&args[1..]),
        "pareto" => handle_pareto(&args[1..]),
        "lsp" => handle_lsp(&args[1..]),
        "migrate" => handle_migrate(&args[1..]),
        other => {
            write_stderr_line(&format!("error: unknown command `{other}`\n\n{HELP_TEXT}"));
            ExitCode::from(2)
        }
    }
}


fn handle_migrate(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        let _ = write_stdout_line("Usage: giftc migrate <file.gift>  # Lossless rowan CST migration to v2.4 single-brace style");
        return ExitCode::SUCCESS;
    }
    let path = &args[0];
    match std::fs::read_to_string(path) {
        Ok(src) => {
            match gift_v1_frontend::unified_cst::format_unified_source(
                &src,
                gift_v1_frontend::unified_cst::UnifiedFmtStyle::BracePrimary,
            ) {
                Ok(migrated) => match write_stdout_line(&migrated) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                },
                Err(e) => {
                    write_stderr_line(&format!("E-MIGRATE-FAILED: {e}"));
                    ExitCode::FAILURE
                }
            }
        }
        Err(e) => {
            write_stderr_line(&format!("E-IO-READ: {path}: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn handle_check(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    let mut deep = false;
    let mut sarif = false;
    let mut legacy_ir = false;
    let mut llm_compact = false;

    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--deep" => deep = true,
            "--legacy-ir" => legacy_ir = true,
            "--llm-compact" => llm_compact = true,
            "--sarif" => {
                deep = true;
                sarif = true;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc check <file.gift> [--json] [--legacy-ir]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc check`"));
                return ExitCode::from(2);
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return ExitCode::from(2);
                }
                path = Some(PathBuf::from(s));
            }
        }
    }

    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc check`");
        return ExitCode::from(2);
    };

    if deep {
        return match cmd_check_deep(&file_path, sarif) {
            Ok(output) => match write_stdout_line(&output) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err(err_output) => {
                if sarif {
                    let _ = write_stdout_line(&err_output);
                } else {
                    write_stderr_line(&err_output);
                }
                ExitCode::FAILURE
            }
        };
    }

    if llm_compact {
        let _ = gift_cli::llm_compact_diag::render_llm_compact_batch(&[]);
    }
    let check_result = if legacy_ir {
        cmd_check_legacy(&file_path, json)
    } else {
        cmd_check(&file_path, json)
    };
    match check_result {
        Ok(output) => match write_stdout_line(&output) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err_output) => {
            if llm_compact {
                let diag = gift_cli::llm_compact_diag::CompactDiagnostic {
                    code: "E-CHK-FAILED".to_string(),
                    file: file_path.display().to_string(),
                    line: 1,
                    col: 1,
                    witness: err_output.lines().next().unwrap_or("check failed").to_string(),
                    patch: "run `giftc check --json` for full counterexample".to_string(),
                };
                let _ = write_stdout_line(&diag.render_line());
            } else if json {
                let _ = write_stdout_line(&err_output);
            } else {
                write_stderr_line(&err_output);
            }
            ExitCode::FAILURE
        }
    }
}

fn handle_run(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut fuel: u64 = DEFAULT_FUEL;
    let mut legacy_ir = false;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "--fuel" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--fuel` requires an integer argument");
                    return ExitCode::from(2);
                };
                match val.parse::<u64>() {
                    Ok(parsed) => fuel = parsed,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--fuel` value `{val}`"));
                        return ExitCode::from(2);
                    }
                }
                idx += 2;
            }
            "--legacy-ir" => {
                legacy_ir = true;
                idx += 1;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc run <file.gift> [--fuel <N>] [--legacy-ir]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc run`"));
                return ExitCode::from(2);
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return ExitCode::from(2);
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc run`");
        return ExitCode::from(2);
    };

    let run_res = if legacy_ir {
        cmd_run_legacy(&file_path, fuel)
    } else {
        cmd_run(&file_path, fuel)
    };
    match run_res {
        Ok(result) => match write_stdout_line(&result.to_string()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_build(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut workspace_manifest: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut legacy_ir = false;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "--workspace" => {
                let Some(m) = args.get(idx + 1) else {
                    write_stderr_line("error: `--workspace` requires a gift.toml path");
                    return ExitCode::from(2);
                };
                workspace_manifest = Some(PathBuf::from(m));
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "--legacy-ir" => {
                legacy_ir = true;
                idx += 1;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc build <file.gift> [--out <dir> | -o <dir>] [--legacy-ir]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc build`"));
                return ExitCode::from(2);
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return ExitCode::from(2);
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("gift_out"));
    if let Some(manifest) = workspace_manifest {
        return match cmd_build_workspace(&manifest, &target_dir) {
            Ok(files) => {
                for f in files {
                    if let Err(code) = write_stdout_line(&f) {
                        return code;
                    }
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                write_stderr_line(&err);
                ExitCode::FAILURE
            }
        };
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc build`");
        return ExitCode::from(2);
    };

    let build_res = if legacy_ir {
        cmd_build_legacy(&file_path, &target_dir)
    } else {
        cmd_build(&file_path, &target_dir)
    };
    match build_res {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_verify(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc verify <proof.gfc1.json>") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if args.len() != 1 || args[0].starts_with('-') {
        write_stderr_line("error: `giftc verify` expects exactly one <proof.gfc1.json> argument");
        return ExitCode::from(2);
    }

    let proof_path = PathBuf::from(&args[0]);
    match cmd_verify_gfc1(&proof_path) {
        Ok(receipt_json) => match write_stdout_line(&receipt_json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_doctor(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc doctor") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc doctor` does not accept positional arguments");
        return ExitCode::from(2);
    }

    match cmd_doctor() {
        Ok(report_json) => match write_stdout_line(&report_json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err_report) => {
            write_stderr_line(&err_report);
            ExitCode::FAILURE
        }
    }
}

fn handle_fmt(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut check_only = false;
    let mut legacy_ir = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check_only = true,
            "--legacy-ir" => legacy_ir = true,
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc fmt <file.gift> [--check] [--legacy-ir]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc fmt`"));
                return ExitCode::from(2);
            }
            s => path = Some(PathBuf::from(s)),
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc fmt`");
        return ExitCode::from(2);
    };
    let fmt_res = if legacy_ir {
        cmd_fmt_legacy(&file_path, check_only)
    } else {
        cmd_fmt(&file_path, check_only)
    };
    match fmt_res {
        Ok(out) => match write_stdout_line(&out) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_doc(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc doc <file.gift> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc doc`");
        return ExitCode::from(2);
    };
    let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("gift_docs"));
    match cmd_doc(&file_path, &target_dir) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_test(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut seeds: usize = 32;
    let mut legacy_ir = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--seeds" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--seeds` requires an integer");
                    return ExitCode::from(2);
                };
                match val.parse::<usize>() {
                    Ok(n) => seeds = n,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--seeds` value `{val}`"));
                        return ExitCode::from(2);
                    }
                }
                idx += 2;
            }
            "--legacy-ir" => {
                legacy_ir = true;
                idx += 1;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc test <file.gift> [--seeds <N>] [--legacy-ir]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc test`");
        return ExitCode::from(2);
    };
    let test_res = if legacy_ir {
        cmd_test_dst_legacy(&file_path, seeds)
    } else {
        cmd_test_dst(&file_path, seeds)
    };
    match test_res {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

const WORKSPACE_USAGE: &str = "\
USAGE:
    giftc workspace <gift.toml>
    giftc workspace <check|build|run> <dir_or_files...> [--entry <fn_name>] [--out <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkspaceSpineArgs {
    mode: String,
    inputs: Vec<PathBuf>,
    entry: String,
    out_dir: Option<PathBuf>,
}

fn parse_workspace_spine_args(
    mode: &str,
    args: &[String],
) -> Result<Option<WorkspaceSpineArgs>, String> {
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut entry = "main".to_string();
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--entry" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--entry` requires a function name".to_string());
                };
                entry = val.clone();
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--out` requires a directory argument".to_string());
                };
                out_dir = Some(PathBuf::from(val));
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc workspace {mode}`"));
            }
            s => {
                inputs.push(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    if inputs.is_empty() {
        return Err(format!(
            "error: missing <dir_or_files...> argument for `giftc workspace {mode}`"
        ));
    }

    Ok(Some(WorkspaceSpineArgs {
        mode: mode.to_string(),
        inputs,
        entry,
        out_dir,
    }))
}

fn collect_gift_paths_recursive(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("error: failed to read directory `{}`: {e}", dir.display()))?;
    let mut child_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|e| {
            format!("error: failed to read entry in `{}`: {e}", dir.display())
        })?;
        child_paths.insert(entry.path());
    }
    for path in child_paths {
        if path.is_dir() {
            collect_gift_paths_recursive(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("gift") {
            out.insert(path);
        }
    }
    Ok(())
}

fn collect_gift_source_files(inputs: &[PathBuf]) -> Result<Vec<SourceFile>, String> {
    let mut sorted_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for input in inputs {
        if input.is_dir() {
            collect_gift_paths_recursive(input, &mut sorted_paths)?;
        } else if input.is_file() {
            sorted_paths.insert(input.clone());
        } else {
            return Err(format!("error: path `{}` does not exist", input.display()));
        }
    }

    if sorted_paths.is_empty() {
        return Err("error: no `.gift` files found in the provided paths".to_string());
    }

    let mut files = Vec::with_capacity(sorted_paths.len());
    for path in sorted_paths {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("error: failed to read `{}`: {e}", path.display()))?;
        files.push(SourceFile {
            path: path.display().to_string(),
            content,
        });
    }
    Ok(files)
}

fn sanitize_identifier(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        trimmed
    } else {
        format!("gift_{trimmed}")
    }
}

fn execute_workspace_spine(parsed: &WorkspaceSpineArgs) -> Result<String, (u8, String)> {
    let files = collect_gift_source_files(&parsed.inputs).map_err(|e| (1u8, e))?;
    let crate_name = parsed
        .out_dir
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_workspace"))
        .unwrap_or_else(|| "gift_workspace".to_string());

    let compiled = gift_v1_frontend::spine_workspace_compiler::compile_workspace_spine(
        &crate_name,
        &files,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
        (1u8, rendered.join("\n"))
    })?;

    match parsed.mode.as_str() {
        "check" => {
            let report = serde_json::json!({
                "ok": true,
                "mode": "check",
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": compiled.check_report.stages_passed,
                "module_count": compiled.check_report.module_count,
                "wall2_designs_verified": compiled.check_report.wall2_designs_verified,
                "hot_path_zero_alloc": compiled.rust_artifact.hot_path_zero_alloc,
                "clones_eliminated": compiled.rust_artifact.clones_eliminated,
            });
            Ok(report.to_string())
        }
        "build" => {
            let emitted_rust0_path = if let Some(ref out_dir) = parsed.out_dir {
                let src_dir = out_dir.join("src");
                std::fs::create_dir_all(&src_dir).map_err(|e| {
                    (
                        1u8,
                        format!("error: failed to create `{}`: {e}", src_dir.display()),
                    )
                })?;
                let cargo_path = out_dir.join("Cargo.toml");
                let lib_path = src_dir.join("lib.rs");
                std::fs::write(&cargo_path, &compiled.rust_artifact.cargo_toml).map_err(|e| {
                    (
                        1u8,
                        format!("error: failed to write `{}`: {e}", cargo_path.display()),
                    )
                })?;
                std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs).map_err(|e| {
                    (
                        1u8,
                        format!("error: failed to write `{}`: {e}", lib_path.display()),
                    )
                })?;
                Some(lib_path.display().to_string())
            } else {
                None
            };

            let report = serde_json::json!({
                "ok": true,
                "mode": "build",
                "crate_name": crate_name,
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": compiled.check_report.stages_passed,
                "emitted_rust0_path": emitted_rust0_path,
                "lib_rs_bytes": compiled.rust_artifact.lib_rs.len(),
                "hot_path_zero_alloc": compiled.rust_artifact.hot_path_zero_alloc,
                "clones_eliminated": compiled.rust_artifact.clones_eliminated,
            });
            Ok(report.to_string())
        }
        "run" => {
            let vm_run = gift_v1_frontend::spine_workspace_compiler::run_workspace_on_vm(
                &files,
                &parsed.entry,
            )
            .map_err(|diags| {
                let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
                (1u8, rendered.join("\n"))
            })?;

            let mut stages_passed = compiled.check_report.stages_passed;
            if !stages_passed.iter().any(|s| s == "stage6_vm") {
                stages_passed.push("stage6_vm".to_string());
            }

            let report = serde_json::json!({
                "ok": true,
                "mode": "run",
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": stages_passed,
                "entry": vm_run.entry_fn,
                "value": format!("{:?}", vm_run.value),
                "fuel_used": vm_run.fuel_used,
                "wcf_upper": vm_run.wcf_upper,
            });
            Ok(report.to_string())
        }
        other => Err((2u8, format!("error: unknown workspace mode `{other}`"))),
    }
}

fn handle_workspace(args: &[String]) -> ExitCode {
    if args.is_empty() {
        write_stderr_line(WORKSPACE_USAGE);
        return ExitCode::from(2);
    }
    if args[0] == "-h" || args[0] == "--help" {
        return match write_stdout_line(WORKSPACE_USAGE) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }

    if matches!(args[0].as_str(), "check" | "build" | "run") {
        let mode = args[0].as_str();
        let parsed = match parse_workspace_spine_args(mode, &args[1..]) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return match write_stdout_line(WORKSPACE_USAGE) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            Err(msg) => {
                write_stderr_line(&msg);
                return ExitCode::from(2);
            }
        };
        return match execute_workspace_spine(&parsed) {
            Ok(json) => match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err((code, msg)) => {
                write_stderr_line(&msg);
                ExitCode::from(code)
            }
        };
    }

    if args.len() != 1 {
        write_stderr_line(WORKSPACE_USAGE);
        return ExitCode::from(2);
    }
    match cmd_workspace(&PathBuf::from(&args[0])) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_repro(args: &[String]) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut epoch: u64 = 1_764_000_000;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--epoch" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--epoch` requires an integer");
                    return ExitCode::from(2);
                };
                match val.parse::<u64>() {
                    Ok(n) => epoch = n,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--epoch` value `{val}`"));
                        return ExitCode::from(2);
                    }
                }
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc repro <dir> [--epoch <N>]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                dir = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(target) = dir else {
        write_stderr_line("error: missing <dir> argument for `giftc repro`");
        return ExitCode::from(2);
    };
    match cmd_repro(&target, epoch) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_project(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc project <file-or-dir> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(src) = target else {
        write_stderr_line("error: missing <file-or-dir> argument for `giftc project`");
        return ExitCode::from(2);
    };
    let out = out_dir.unwrap_or_else(|| PathBuf::from("gift_graphs"));
    match cmd_project(&src, &out) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_lsp(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc lsp") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    match lsp_v1_server::run_stdio_loop(stdin.lock(), stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            write_stderr_line(&format!("lsp error: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn handle_bindgen(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--out" | "-o" => {
                let Some(d) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(d));
                idx += 2;
            }
            s => {
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(src) = target else {
        write_stderr_line("error: missing <file-or-dir> for `giftc bindgen`");
        return ExitCode::from(2);
    };
    let out = out_dir.unwrap_or_else(|| PathBuf::from("gift_sdk"));
    match cmd_bindgen(&src, &out) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_docs_sync(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut verify_ssot = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--verify-ssot" => {
                verify_ssot = true;
                idx += 1;
            }
            "--out" | "-o" => {
                let Some(d) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(d));
                idx += 2;
            }
            s => {
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    if let Some(out) = out_dir {
        if verify_ssot {
            write_stderr_line("error: `--verify-ssot` cannot be combined with per-project `--out`");
            return ExitCode::from(2);
        }
        let Some(src) = target else {
            write_stderr_line("error: missing <dir> for `giftc docs-sync <dir> --out <dir>`");
            return ExitCode::from(2);
        };
        return match cmd_docs_sync(&src, &out) {
            Ok(json) => match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err(err) => {
                write_stderr_line(&err);
                ExitCode::FAILURE
            }
        };
    }

    let repo_root = target.unwrap_or_else(|| PathBuf::from("."));
    match gift_cli::cmd_docs_sync_monorepo(&repo_root, verify_ssot) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = gift_cli::v27_cli_dispatch::try_dispatch_v27_subcommand(&args[1..]) {
        std::process::exit(code);
    }
    dispatch(&args[1..])
}

fn handle_spine(args: &[String]) -> ExitCode {
    if args.len() < 2 {
        write_stderr_line("USAGE: giftc spine <check|build|run> <file.gift> [--out <dir>]");
        return ExitCode::from(2);
    }
    let sub = args[0].as_str();
    let path = PathBuf::from(&args[1]);
    let src = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            write_stderr_line(&format!("error: failed to read `{}`: {e}", path.display()));
            return ExitCode::from(1);
        }
    };
    let file_name = path.display().to_string();
    match sub {
        "check" => match gift_v1_frontend::spine_driver::spine_check_source(&file_name, &src) {
            Ok(rep) => {
                let json = serde_json::to_string(&rep).unwrap_or_else(|_| "{}".to_string());
                match write_stdout_line(&json) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(c) => c,
                }
            }
            Err(diags) => {
                for d in diags {
                    write_stderr_line(&d.render_human());
                }
                ExitCode::from(1)
            }
        },
        "build" => match gift_v1_frontend::spine_driver::spine_build_source(
            "gift_spine_app",
            &file_name,
            &src,
        ) {
            Ok(out) => {
                let json = format!(
                    r#"{{"ok":true,"hot_path_zero_alloc":{},"clones_eliminated":{}}}"#,
                    out.rust_artifact.hot_path_zero_alloc, out.rust_artifact.clones_eliminated
                );
                match write_stdout_line(&json) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(c) => c,
                }
            }
            Err(diags) => {
                for d in diags {
                    write_stderr_line(&d.render_human());
                }
                ExitCode::from(1)
            }
        },
        "run" => match gift_v1_frontend::spine_driver::spine_run_source(&file_name, &src, "main") {
            Ok(run) => {
                let json = format!(
                    r#"{{"entry":"{}","value":"{:?}","fuel_used":{},"wcf_upper":{}}}"#,
                    run.entry_fn, run.value, run.fuel_used, run.wcf_upper
                );
                match write_stdout_line(&json) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(c) => c,
                }
            }
            Err(diags) => {
                for d in diags {
                    write_stderr_line(&d.render_human());
                }
                ExitCode::from(1)
            }
        },
        other => {
            write_stderr_line(&format!("error: unknown spine subcommand `{other}`"));
            ExitCode::from(2)
        }
    }
}

fn parse_u64_seed(raw: &str) -> Result<u64, String> {
    let cleaned = raw.replace('_', "");
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).map_err(|_| format!("error: invalid hex seed `{raw}`"))
    } else {
        cleaned
            .parse::<u64>()
            .map_err(|_| format!("error: invalid seed `{raw}`"))
    }
}

#[derive(serde::Serialize)]
struct FuzzMasterSuiteResult {
    suite: &'static str,
    total_cases: usize,
    panics_caught: usize,
    failures: usize,
}

#[derive(serde::Serialize)]
struct FuzzMasterSummary {
    ok: bool,
    mode: &'static str,
    seed: u64,
    suites_run: usize,
    total_cases: usize,
    total_panics_caught: usize,
    total_failures: usize,
    suites: Vec<FuzzMasterSuiteResult>,
}

fn run_fuzz_master(seed: u64, per_suite_cases: usize) -> (String, bool) {
    let comb =
        gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(seed, per_suite_cases);
    let ergo = gift_v1_frontend::combinatorial_fuzzer::run_ergonomic_combinatorial_oracle(
        seed.wrapping_add(1),
        per_suite_cases,
    );
    let generics = gift_v1_frontend::spine_generics_fuzzer::run_generics_combinatorial_oracle(
        seed.wrapping_add(2),
        per_suite_cases,
    );
    let nested_generics =
        gift_v1_frontend::spine_generics_fuzzer::run_nested_generics_and_records_oracle(
            seed.wrapping_add(3),
            per_suite_cases,
        );
    let ownership =
        gift_v1_frontend::spine_ownership_pattern_fuzzer::run_ownership_pattern_oracle(
            seed.wrapping_add(4),
            per_suite_cases,
        );
    let totality =
        gift_v1_frontend::spine_totality_loop_fuzzer::run_totality_loop_and_wcf_oracle(
            seed.wrapping_add(5),
            per_suite_cases,
        );
    let decimal = gift_v1_frontend::spine_decimal_duration_fuzzer::run_decimal_duration_oracle(
        seed.wrapping_add(6),
        per_suite_cases,
    );
    let collection = gift_v1_frontend::spine_collection_std_fuzzer::run_collection_std_oracle(
        seed.wrapping_add(7),
        per_suite_cases,
    );
    let security =
        gift_v1_frontend::spine_security_ifc_fuzzer::run_security_ifc_coherence_fuzzer(
            seed.wrapping_add(8),
            per_suite_cases,
        );
    let adversarial =
        gift_v1_frontend::adversarial_lexer_parser_fuzzer::run_adversarial_syntax_fuzzer(
            seed.wrapping_add(9),
            per_suite_cases,
        );
    let workspace = gift_v1_frontend::spine_workspace_fuzzer::run_workspace_combinatorial_oracle(
        seed.wrapping_add(10),
        per_suite_cases,
    );

    let suites = vec![
        FuzzMasterSuiteResult {
            suite: "combinatorial",
            total_cases: comb.total_cases,
            panics_caught: comb.panics_caught,
            failures: comb.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "ergonomic",
            total_cases: ergo.total_cases,
            panics_caught: ergo.panics_caught,
            failures: ergo.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "generics",
            total_cases: generics.total_cases,
            panics_caught: generics.panics_caught,
            failures: generics.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "nested_generics",
            total_cases: nested_generics.total_cases,
            panics_caught: nested_generics.panics_caught,
            failures: nested_generics.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "ownership_pattern",
            total_cases: ownership.total_cases,
            panics_caught: ownership.panics_caught,
            failures: ownership.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "totality_loop",
            total_cases: totality.oracle_report.total_cases,
            panics_caught: totality.oracle_report.panics_caught,
            failures: totality.oracle_report.failures.len() + totality.wcf_violations.len(),
        },
        FuzzMasterSuiteResult {
            suite: "decimal_duration",
            total_cases: decimal.total_cases,
            panics_caught: decimal.panics_caught,
            failures: decimal.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "collection_std",
            total_cases: collection.total_cases,
            panics_caught: collection.panics_caught,
            failures: collection.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "security_ifc",
            total_cases: security.total_cases,
            panics_caught: security.panics_caught,
            failures: security.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "adversarial_syntax",
            total_cases: adversarial.total_cases,
            panics_caught: adversarial.panics_caught,
            failures: adversarial.failures.len() + adversarial.unexpected_accepts,
        },
        FuzzMasterSuiteResult {
            suite: "workspace",
            total_cases: workspace.total_workspaces,
            panics_caught: workspace.panics_caught,
            failures: workspace.failures.len(),
        },
    ];

    let total_cases: usize = suites.iter().map(|s| s.total_cases).sum();
    let total_panics_caught: usize = suites.iter().map(|s| s.panics_caught).sum();
    let total_failures: usize = suites.iter().map(|s| s.failures).sum();
    let ok = total_panics_caught == 0 && total_failures == 0;

    let summary = FuzzMasterSummary {
        ok,
        mode: "master",
        seed,
        suites_run: suites.len(),
        total_cases,
        total_panics_caught,
        total_failures,
        suites,
    };
    let json = serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string());
    (json, ok)
}

fn handle_fuzz(args: &[String]) -> ExitCode {
    let mut cases: usize = 100;
    let mut cases_explicit = false;
    let mut seed: u64 = 0x2026_1125;
    let mut ergonomic = false;
    let mut constitution = false;
    let mut master = false;
    let mut repro = false;
    let mut repro_seed: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc fuzz [--cases <N>] [--seed <S>] [--ergonomic] [--constitution] [--master] [--repro <S>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            "--cases" if i + 1 < args.len() => {
                if let Ok(n) = args[i + 1].parse::<usize>() {
                    cases = n;
                    cases_explicit = true;
                }
                i += 2;
            }
            "--seed" if i + 1 < args.len() => {
                match parse_u64_seed(&args[i + 1]) {
                    Ok(s) => seed = s,
                    Err(msg) => {
                        write_stderr_line(&msg);
                        return ExitCode::from(2);
                    }
                }
                i += 2;
            }
            "--ergonomic" => {
                ergonomic = true;
                i += 1;
            }
            "--constitution" => {
                constitution = true;
                i += 1;
            }
            "--master" => {
                master = true;
                i += 1;
            }
            "--repro" => {
                repro = true;
                if let Some(next) = args.get(i + 1) {
                    if !next.starts_with('-') {
                        match parse_u64_seed(next) {
                            Ok(s) => repro_seed = Some(s),
                            Err(msg) => {
                                write_stderr_line(&msg);
                                return ExitCode::from(2);
                            }
                        }
                        i += 2;
                    } else {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }

    if master {
        let per_suite = if cases_explicit { cases } else { 20 };
        let (json, ok) = run_fuzz_master(seed, per_suite);
        let _ = write_stdout_line(&json);
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    if repro {
        let target_seed = repro_seed.unwrap_or(seed);
        let repro_cases = if cases_explicit { cases.max(1) } else { 1 };
        let corpus = gift_v1_frontend::combinatorial_fuzzer::generate_combinatorial_corpus(
            target_seed,
            repro_cases,
        );
        let rep =
            gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(target_seed, repro_cases);
        let ok = rep.panics_caught == 0 && rep.failures.is_empty();
        let first_case = corpus.first();
        let json = serde_json::json!({
            "ok": ok,
            "mode": "repro",
            "seed": target_seed,
            "total_cases": rep.total_cases,
            "valid_passed": rep.valid_passed,
            "invalid_rejected_with_diag": rep.invalid_rejected_with_diag,
            "panics_caught": rep.panics_caught,
            "failures": rep.failures.len(),
            "first_case_kind": first_case.map(|c| format!("{:?}", c.kind)),
            "first_case_expect_valid": first_case.map(|c| c.expect_valid),
            "first_case_entry": first_case.map(|c| c.expected_entry.as_str()),
            "first_case_source_bytes": first_case.map(|c| c.source.len()),
        });
        let _ = write_stdout_line(&json.to_string());
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    if constitution {
        let rep =
            gift_v1_frontend::diagnostic_mutation_suite::verify_all_65_diagnostic_codes_proof_grade();
        let json = serde_json::json!({
            "mode": "constitution",
            "total_catalog_codes": rep.total_catalog_codes,
            "verified_proof_grade_codes": rep.verified_proof_grade_codes,
            "prefixes_verified": rep.prefixes_verified.len(),
            "zero_jargon_violations": rep.zero_jargon_violations,
            "sarif_valid": rep.sarif_valid,
        });
        let _ = write_stdout_line(&json.to_string());
        return if rep.verified_proof_grade_codes == rep.total_catalog_codes
            && rep.zero_jargon_violations == 0
            && rep.sarif_valid
        {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    if ergonomic {
        let rep =
            gift_v1_frontend::combinatorial_fuzzer::run_ergonomic_combinatorial_oracle(seed, cases);
        let json = format!(
            r#"{{"mode":"ergonomic","total_cases":{},"valid_passed":{},"invalid_rejected_with_diag":{},"panics_caught":{},"failures":{}}}"#,
            rep.total_cases,
            rep.valid_passed,
            rep.invalid_rejected_with_diag,
            rep.panics_caught,
            rep.failures.len()
        );
        let _ = write_stdout_line(&json);
        return if rep.panics_caught == 0 && rep.failures.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    let rep = gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(seed, cases);
    let json = format!(
        r#"{{"total_cases":{},"valid_passed":{},"invalid_rejected_with_diag":{},"panics_caught":{},"failures":{}}}"#,
        rep.total_cases,
        rep.valid_passed,
        rep.invalid_rejected_with_diag,
        rep.panics_caught,
        rep.failures.len()
    );
    let _ = write_stdout_line(&json);
    if rep.panics_caught == 0 && rep.failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

// ============================================================================
// Phase D Subcommand 2: `giftc audit <file.gift> [--strict]`
// ============================================================================

const AUDIT_USAGE: &str = "USAGE: giftc audit <file.gift> [--strict]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct AuditArgs {
    file: PathBuf,
    strict: bool,
}

fn parse_audit_args(args: &[String]) -> Result<Option<AuditArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut strict = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--strict" => strict = true,
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc audit`"));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
            }
        }
    }

    let Some(file_path) = file else {
        return Err("error: missing <file.gift> argument for `giftc audit`".to_string());
    };

    Ok(Some(AuditArgs {
        file: file_path,
        strict,
    }))
}

fn count_borrow_first_ref_params(lib_rs: &str) -> usize {
    let mut count = 0usize;
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub fn ") && !trimmed.starts_with("fn ") {
            continue;
        }
        let Some(open_idx) = trimmed.find('(') else {
            continue;
        };
        let Some(close_rel) = trimmed[open_idx + 1..].find(')') else {
            continue;
        };
        let params_str = &trimmed[open_idx + 1..open_idx + 1 + close_rel];
        for param in params_str.split(',') {
            let p = param.trim();
            if p.is_empty() || p.starts_with('&') || p.starts_with("self") {
                continue;
            }
            if let Some((_, rhs)) = p.split_once(':') {
                let ty = rhs.trim();
                if ty.starts_with('&') && !ty.starts_with("&mut ") {
                    count += 1;
                }
            }
        }
    }
    count
}

fn execute_audit(parsed: &AuditArgs) -> Result<(String, bool), (u8, String)> {
    let src = std::fs::read_to_string(&parsed.file).map_err(|e| {
        (
            1u8,
            format!("error: failed to read `{}`: {e}", parsed.file.display()),
        )
    })?;
    let file_name = parsed.file.display().to_string();
    let crate_name = parsed
        .file
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_audit_crate"))
        .unwrap_or_else(|| "gift_audit_crate".to_string());

    let audit = gift_v1_frontend::rust_codegen_quality_auditor::compile_and_audit_gift_quality(
        &crate_name,
        &file_name,
        &src,
    )
    .map_err(|e| (1u8, e))?;

    let built =
        gift_v1_frontend::spine_driver::spine_build_source(&crate_name, &file_name, &src).map_err(
            |diags| {
                let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
                (1u8, rendered.join("\n"))
            },
        )?;
    let borrow_first_ref_count = count_borrow_first_ref_params(&built.rust_artifact.lib_rs);

    let canonical_source = match gift_v1_frontend::surface_desugarer::desugar_surface_gift(&src) {
        Ok(rep) => rep.canonical_source,
        Err(_) => src.clone(),
    };
    let program = gift_v1_frontend::parse(&canonical_source)
        .map_err(|diag| (1u8, format!("error[{}]: {}", diag.code, diag.message)))?;
    let erasure =
        gift_v1_frontend::spine_proof_erasure_bridge::analyze_and_emit_proof_erased(&program)
            .map_err(|e| (1u8, e))?;

    let strict_passed = !parsed.strict || audit.quality_score_bps >= 10_000;
    let report = serde_json::json!({
        "ok": strict_passed,
        "file": file_name,
        "quality_score_bps": audit.quality_score_bps,
        "forbid_unsafe_code": audit.forbid_unsafe_present,
        "zero_unsafe_blocks": audit.zero_unsafe_blocks,
        "zero_hot_path_heap_allocs": audit.zero_heap_alloc_on_hot_path,
        "zero_redundant_clones": audit.zero_redundant_clones,
        "zero_dyn_dispatch": audit.zero_dyn_dispatch,
        "zero_nondeterministic_hash": audit.zero_nondeterministic_hash,
        "borrow_first_ref_count": borrow_first_ref_count,
        "repr_c_align_64": audit.cache_line_aligned_designs,
        "release_profile_lto_fat": audit.release_profile_lto_fat,
        "violations": audit.violations,
        "proof_erasure": {
            "erased_sites": erasure.erased_sites,
            "total_arith_sites": erasure.total_arith_sites,
            "retained_checked_sites": erasure.retained_checked_sites,
            "wall2_certified_designs": erasure.wall2_certified_designs,
            "erasure_ratio_bps": erasure.erasure_ratio_bps,
            "ratio": format!("{}/{}", erasure.erased_sites, erasure.total_arith_sites),
        },
    });

    Ok((report.to_string(), strict_passed))
}

fn handle_audit(args: &[String]) -> ExitCode {
    let parsed = match parse_audit_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(AUDIT_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_audit(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D Subcommand 3: `giftc multitarget <file.gift> [--out <dir>]`
// ============================================================================

const MULTITARGET_USAGE: &str = "USAGE: giftc multitarget <file.gift> [--out <dir> | -o <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct MultitargetArgs {
    file: PathBuf,
    out_dir: Option<PathBuf>,
}

fn parse_multitarget_args(args: &[String]) -> Result<Option<MultitargetArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    return Err("error: `--out` requires a directory argument".to_string());
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc multitarget`"));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file_path) = file else {
        return Err("error: missing <file.gift> argument for `giftc multitarget`".to_string());
    };

    Ok(Some(MultitargetArgs {
        file: file_path,
        out_dir,
    }))
}

fn execute_multitarget(parsed: &MultitargetArgs) -> Result<String, (u8, String)> {
    let src = std::fs::read_to_string(&parsed.file).map_err(|e| {
        (
            1u8,
            format!("error: failed to read `{}`: {e}", parsed.file.display()),
        )
    })?;
    let file_name = parsed.file.display().to_string();
    let project_name = parsed
        .file
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_multitarget"))
        .unwrap_or_else(|| "gift_multitarget".to_string());

    let bundle = gift_v1_frontend::spine_multitarget_emitter::emit_spine_multitarget_bundle(
        &project_name,
        &file_name,
        &src,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
        (1u8, rendered.join("\n"))
    })?;

    let wasm_policy_json =
        gift_v1_frontend::spine_multitarget_emitter::emit_spine_wasm_policy_json(
            &project_name,
            &file_name,
            &src,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?;

    let mut written_files: Vec<String> = Vec::new();
    if let Some(ref out_dir) = parsed.out_dir {
        let rust0_src = out_dir.join("rust0").join("src");
        std::fs::create_dir_all(&rust0_src).map_err(|e| {
            (
                1u8,
                format!("error: failed to create `{}`: {e}", rust0_src.display()),
            )
        })?;

        let artifacts: Vec<(PathBuf, &str)> = vec![
            (
                out_dir.join("rust0").join("Cargo.toml"),
                &bundle.rust0_artifact.cargo_toml,
            ),
            (rust0_src.join("lib.rs"), &bundle.rust0_artifact.lib_rs),
            (out_dir.join(format!("{project_name}.wit")), &bundle.wasm_wit),
            (out_dir.join("wasm_policy.json"), &wasm_policy_json),
            (out_dir.join("no_std.rs"), &bundle.no_std_rs),
            (out_dir.join("openapi.json"), &bundle.openapi_json),
            (
                out_dir.join(format!("{project_name}.proto")),
                &bundle.protobuf_proto,
            ),
            (
                out_dir.join(format!("{project_name}.d.ts")),
                &bundle.typescript_dts,
            ),
            (
                out_dir.join(format!("{project_name}.pyi")),
                &bundle.python_pyi,
            ),
        ];

        for (path, content) in artifacts {
            std::fs::write(&path, content).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to write `{}`: {e}", path.display()),
                )
            })?;
            written_files.push(path.display().to_string());
        }
    }

    let report = serde_json::json!({
        "ok": true,
        "project": project_name,
        "file": file_name,
        "stages_passed": bundle.check_report.stages_passed,
        "wasm32_wasip2_wit_bytes": bundle.wasm_wit.len(),
        "wasm32_wasip2_has_world": bundle.wasm_wit.contains("world "),
        "zero_wasi_policy_bytes": wasm_policy_json.len(),
        "no_std_bytes": bundle.no_std_rs.len(),
        "no_std_present": bundle.no_std_rs.contains("#![no_std]"),
        "max_stack_bytes_ptr4": bundle.max_stack_bytes_ptr4,
        "ptr4_within_16kib_budget": bundle.max_stack_bytes_ptr4 <= 16_384,
        "openapi_3_1_bytes": bundle.openapi_json.len(),
        "protobuf_v3_bytes": bundle.protobuf_proto.len(),
        "typescript_dts_bytes": bundle.typescript_dts.len(),
        "python_pyi_bytes": bundle.python_pyi.len(),
        "written_files": written_files,
    });
    Ok(report.to_string())
}

fn handle_multitarget(args: &[String]) -> ExitCode {
    let parsed = match parse_multitarget_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(MULTITARGET_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_multitarget(&parsed) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D Subcommand 4: `giftc dst <file.gift> [--seeds <N>] [--steps <M>]`
// ============================================================================

const DST_USAGE: &str = "USAGE: giftc dst <file.gift> [--seeds <N>] [--steps <M>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct DstArgs {
    file: PathBuf,
    seeds: usize,
    steps: usize,
}

fn parse_dst_args(args: &[String]) -> Result<Option<DstArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut seeds: usize = 32;
    let mut steps: usize = 64;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--seeds" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--seeds` requires an integer argument".to_string());
                };
                seeds = val
                    .parse::<usize>()
                    .map_err(|_| format!("error: invalid `--seeds` value `{val}`"))?;
                idx += 2;
            }
            "--steps" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--steps` requires an integer argument".to_string());
                };
                steps = val
                    .parse::<usize>()
                    .map_err(|_| format!("error: invalid `--steps` value `{val}`"))?;
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc dst`"));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file_path) = file else {
        return Err("error: missing <file.gift> argument for `giftc dst`".to_string());
    };

    Ok(Some(DstArgs {
        file: file_path,
        seeds,
        steps,
    }))
}

fn execute_dst(parsed: &DstArgs) -> Result<(String, bool), (u8, String)> {
    let src = std::fs::read_to_string(&parsed.file).map_err(|e| {
        (
            1u8,
            format!("error: failed to read `{}`: {e}", parsed.file.display()),
        )
    })?;
    let file_name = parsed.file.display().to_string();

    let rep = gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine(
        &file_name,
        &src,
        parsed.seeds,
        parsed.steps,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
        (1u8, rendered.join("\n"))
    })?;

    let report = serde_json::json!({
        "ok": rep.all_invariants_held,
        "file": file_name,
        "wall2_static_proof_count": rep.check_report.wall2_designs_verified,
        "designs_simulated": rep.designs_simulated,
        "seeds_per_design": rep.seeds_per_design,
        "steps_per_seed": parsed.steps,
        "total_transitions_executed": rep.total_transitions_executed,
        "all_invariants_held": rep.all_invariants_held,
        "dst_summary": rep.dst_summary,
    });
    Ok((report.to_string(), rep.all_invariants_held))
}

fn handle_dst(args: &[String]) -> ExitCode {
    let parsed = match parse_dst_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(DST_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_dst(&parsed) {
        Ok((json, held)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if held {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D++ Subcommand 1: `giftc hygiene <dir_or_files...> [--entry <fn_name>] [--out <dir>]`
// ============================================================================

const HYGIENE_USAGE: &str =
    "USAGE: giftc hygiene <dir_or_files...> [--entry <fn_name>] [--out <dir> | -o <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct HygieneArgs {
    inputs: Vec<PathBuf>,
    entry: String,
    out_dir: Option<PathBuf>,
}

fn parse_hygiene_args(args: &[String]) -> Result<Option<HygieneArgs>, String> {
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut entry = "main".to_string();
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--entry" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--entry` requires a function name".to_string());
                };
                entry = val.clone();
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--out` requires a directory argument".to_string());
                };
                out_dir = Some(PathBuf::from(val));
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc hygiene`"));
            }
            s => {
                inputs.push(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    if inputs.is_empty() {
        return Err("error: missing <dir_or_files...> argument for `giftc hygiene`".to_string());
    }

    Ok(Some(HygieneArgs {
        inputs,
        entry,
        out_dir,
    }))
}

fn execute_hygiene(parsed: &HygieneArgs) -> Result<String, (u8, String)> {
    let files = collect_gift_source_files(&parsed.inputs).map_err(|e| (1u8, e))?;
    let (artifact, report) =
        gift_v1_frontend::spine_deadcode_hygiene_pass::compile_hygienic_workspace_binary_rust0(
            "gift_hygienic_app",
            &files,
            &parsed.entry,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?;

    if let Some(ref out_dir) = parsed.out_dir {
        let src_dir = out_dir.join("src");
        std::fs::create_dir_all(&src_dir).map_err(|e| {
            (
                1u8,
                format!("error: failed to create `{}`: {e}", src_dir.display()),
            )
        })?;
        let cargo_path = out_dir.join("Cargo.toml");
        let lib_path = src_dir.join("lib.rs");
        std::fs::write(&cargo_path, &artifact.cargo_toml).map_err(|e| {
            (
                1u8,
                format!("error: failed to write `{}`: {e}", cargo_path.display()),
            )
        })?;
        std::fs::write(&lib_path, &artifact.lib_rs).map_err(|e| {
            (
                1u8,
                format!("error: failed to write `{}`: {e}", lib_path.display()),
            )
        })?;
    }

    let summary = serde_json::json!({
        "ok": true,
        "entry_fn": parsed.entry,
        "reachable_functions": report.reachable_functions,
        "pruned_dead_functions": report.pruned_dead_functions,
        "pruned_dead_records": report.pruned_dead_records,
        "pruned_dead_enums": report.pruned_dead_enums,
        "unused_locals_prefixed": report.unused_locals_prefixed,
        "zero_allow_attributes_verified": report.zero_allow_attributes_verified,
    });
    Ok(summary.to_string())
}

fn handle_hygiene(args: &[String]) -> ExitCode {
    let parsed = match parse_hygiene_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(HYGIENE_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_hygiene(&parsed) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D++ Subcommand 2: `giftc self-host`
// ============================================================================

const SELF_HOST_USAGE: &str = "USAGE: giftc self-host";

#[derive(serde::Serialize)]
struct SelfHostProgramSummary {
    file_name: String,
    quality_score_bps: u32,
    vm_result: Option<i128>,
    wall2_designs_verified: usize,
    dst_transitions_verified: usize,
    wire_bundle_roundtrip_ok: bool,
}

#[derive(serde::Serialize)]
struct SelfHostSummary {
    ok: bool,
    positive_programs_verified: usize,
    negative_blocks_rejected: usize,
    programs: Vec<SelfHostProgramSummary>,
}

fn execute_self_host() -> Result<(String, bool), (u8, String)> {
    let report = gift_v1_frontend::spine_self_host_suite::run_spine_flagship_self_host_suite()
        .map_err(|err| (1u8, err))?;

    let programs: Vec<SelfHostProgramSummary> = report
        .positive_programs
        .iter()
        .map(|p| SelfHostProgramSummary {
            file_name: p.file_name.clone(),
            quality_score_bps: p.quality_score_bps,
            vm_result: p.vm_result,
            wall2_designs_verified: p.wall2_designs_verified,
            dst_transitions_verified: p.dst_transitions_verified,
            wire_bundle_roundtrip_ok: p.wire_bundle_roundtrip_ok,
        })
        .collect();

    let summary = SelfHostSummary {
        ok: report.all_passed,
        positive_programs_verified: report.positive_programs.len(),
        negative_blocks_rejected: report.negative_blocks_rejected,
        programs,
    };

    let json = serde_json::to_string(&summary)
        .map_err(|e| (1u8, format!("error: failed to serialize self-host report: {e}")))?;
    Ok((json, report.all_passed))
}

fn handle_self_host(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line(SELF_HOST_USAGE) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc self-host` does not accept arguments");
        return ExitCode::from(2);
    }

    match execute_self_host() {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D+++ Subcommand 1: `giftc perf [--iterations <N>]`
// ============================================================================

const PERF_USAGE: &str = "USAGE: giftc perf [--iterations <N>]";
const DEFAULT_PERF_ITERATIONS: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct PerfArgs {
    iterations: u64,
}

#[derive(serde::Serialize)]
struct PerfSummary {
    ok: bool,
    iterations_executed: u64,
    elapsed_micros: u128,
    state_align_bytes: usize,
    state_size_bytes: usize,
    hot_path_heap_allocations: u64,
    initial_conserved_total: i128,
    final_conserved_total: i128,
    conservation_held_bit_exact: bool,
    rustc_zero_warnings: bool,
}

fn parse_perf_args(args: &[String]) -> Result<Option<PerfArgs>, String> {
    let mut iterations = DEFAULT_PERF_ITERATIONS;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--iterations" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--iterations` requires an integer argument".to_string());
                };
                iterations = val
                    .parse::<u64>()
                    .map_err(|_| format!("error: invalid `--iterations` value `{val}`"))?;
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc perf`"));
            }
            s => {
                return Err(format!(
                    "error: unexpected positional argument `{s}` for `giftc perf`"
                ));
            }
        }
    }

    Ok(Some(PerfArgs { iterations }))
}

fn execute_perf(parsed: &PerfArgs) -> Result<(String, bool), (u8, String)> {
    let report =
        gift_v1_frontend::spine_live_perf_verifier::run_live_1m_zero_alloc_step_benchmark(
            parsed.iterations,
        )
        .map_err(|err| (1u8, err))?;

    let passed = report.conservation_held_bit_exact
        && report.rustc_zero_warnings
        && report.hot_path_heap_allocations == 0
        && report.state_align_bytes == 64;

    let summary = PerfSummary {
        ok: passed,
        iterations_executed: report.iterations_executed,
        elapsed_micros: report.elapsed_micros,
        state_align_bytes: report.state_align_bytes,
        state_size_bytes: report.state_size_bytes,
        hot_path_heap_allocations: report.hot_path_heap_allocations,
        initial_conserved_total: report.initial_conserved_total,
        final_conserved_total: report.final_conserved_total,
        conservation_held_bit_exact: report.conservation_held_bit_exact,
        rustc_zero_warnings: report.rustc_zero_warnings,
    };

    let json = serde_json::to_string(&summary)
        .map_err(|e| (1u8, format!("error: failed to serialize perf report: {e}")))?;
    Ok((json, passed))
}

fn handle_perf(args: &[String]) -> ExitCode {
    let parsed = match parse_perf_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(PERF_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_perf(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D+++ Subcommand 2: `giftc nostd-check <file_or_dir...>`
// ============================================================================

const NOSTD_CHECK_USAGE: &str = "USAGE: giftc nostd-check <file_or_dir...>";

#[derive(Debug, Clone, PartialEq, Eq)]
struct NostdCheckArgs {
    inputs: Vec<PathBuf>,
}

#[derive(serde::Serialize)]
struct NostdCheckSummary {
    ok: bool,
    project_name: String,
    rust0_lib_compiled_clean: bool,
    nostd_lib_compiled_clean: bool,
    forbid_unsafe_verified: bool,
    nostd_attribute_verified: bool,
    max_stack_bytes_ptr4: usize,
    within_16kib_stack_budget: bool,
    diagnostics: Vec<String>,
}

fn parse_nostd_check_args(args: &[String]) -> Result<Option<NostdCheckArgs>, String> {
    let mut inputs: Vec<PathBuf> = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc nostd-check`"));
            }
            s => inputs.push(PathBuf::from(s)),
        }
    }

    if inputs.is_empty() {
        return Err(
            "error: missing <file_or_dir...> argument for `giftc nostd-check`".to_string(),
        );
    }

    Ok(Some(NostdCheckArgs { inputs }))
}

fn execute_nostd_check(parsed: &NostdCheckArgs) -> Result<(String, bool), (u8, String)> {
    let report = if parsed.inputs.len() == 1 && parsed.inputs[0].is_file() {
        let single_path = &parsed.inputs[0];
        let source = std::fs::read_to_string(single_path).map_err(|e| {
            (
                1u8,
                format!("error: failed to read `{}`: {e}", single_path.display()),
            )
        })?;
        let file_name = single_path.display().to_string();
        gift_v1_frontend::spine_nostd_live_verifier::verify_live_rustc_nostd_and_rust0_source(
            "gift_nostd_check",
            &file_name,
            &source,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?
    } else {
        let files = collect_gift_source_files(&parsed.inputs).map_err(|e| (1u8, e))?;
        gift_v1_frontend::spine_nostd_live_verifier::verify_live_rustc_nostd_and_rust0_workspace(
            "gift_nostd_ws",
            &files,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?
    };

    let passed = report.rust0_lib_compiled_clean
        && report.nostd_lib_compiled_clean
        && report.forbid_unsafe_verified
        && report.nostd_attribute_verified
        && report.within_16kib_stack_budget
        && report.diagnostics.is_empty();

    let summary = NostdCheckSummary {
        ok: passed,
        project_name: report.project_name,
        rust0_lib_compiled_clean: report.rust0_lib_compiled_clean,
        nostd_lib_compiled_clean: report.nostd_lib_compiled_clean,
        forbid_unsafe_verified: report.forbid_unsafe_verified,
        nostd_attribute_verified: report.nostd_attribute_verified,
        max_stack_bytes_ptr4: report.max_stack_bytes_ptr4,
        within_16kib_stack_budget: report.within_16kib_stack_budget,
        diagnostics: report.diagnostics,
    };

    let json = serde_json::to_string(&summary)
        .map_err(|e| (1u8, format!("error: failed to serialize nostd-check report: {e}")))?;
    Ok((json, passed))
}

fn handle_nostd_check(args: &[String]) -> ExitCode {
    let parsed = match parse_nostd_check_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(NOSTD_CHECK_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_nostd_check(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase Ω Subcommand 1: `giftc cross-crate [<file.gift> | --batch <N>] [--entry <fn_name>]`
// ============================================================================

const CROSS_CRATE_USAGE: &str =
    "USAGE: giftc cross-crate [<file.gift> | --batch <N>] [--entry <fn_name>]";
const DEFAULT_CROSS_CRATE_BATCH: usize = 5;
const CROSS_CRATE_BATCH_SEED: u64 = 0xD68_CC01;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CrossCrateMode {
    Batch(usize),
    SingleFile(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CrossCrateArgs {
    mode: CrossCrateMode,
    entry: String,
}

#[derive(serde::Serialize)]
struct CrossCrateBatchSummary {
    ok: bool,
    cases_verified: usize,
    all_three_engine_bit_exact: bool,
    total_wall2_kernel_proofs: usize,
    receipts:
        Vec<gift_v1_frontend::spine_cross_crate_kernel_bridge::CrossCrateVerificationReceipt>,
}

#[derive(serde::Serialize)]
struct CrossCrateSingleSummary {
    ok: bool,
    program_name: String,
    spine_stages_passed: Vec<String>,
    wall2_kernel_proofs_verified: usize,
    gfc1_wire_envelope_verified: bool,
    gift_vm_crate_value: i128,
    spine_vm_value: i128,
    native_rustc_value: i128,
    three_engine_bit_exact: bool,
}

fn parse_cross_crate_args(args: &[String]) -> Result<Option<CrossCrateArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut batch: Option<usize> = None;
    let mut entry = "main".to_string();
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--batch" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--batch` requires an integer argument".to_string());
                };
                let parsed = val
                    .parse::<usize>()
                    .map_err(|_| format!("error: invalid `--batch` value `{val}`"))?;
                batch = Some(parsed);
                idx += 2;
            }
            "--entry" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--entry` requires a function name".to_string());
                };
                entry = val.clone();
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!(
                    "error: unknown option `{s}` for `giftc cross-crate`"
                ));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let mode = match (file, batch) {
        (Some(_), Some(_)) => {
            return Err(
                "error: cannot combine <file.gift> with `--batch` for `giftc cross-crate`"
                    .to_string(),
            );
        }
        (Some(path), None) => CrossCrateMode::SingleFile(path),
        (None, Some(n)) => CrossCrateMode::Batch(n),
        (None, None) => CrossCrateMode::Batch(DEFAULT_CROSS_CRATE_BATCH),
    };

    Ok(Some(CrossCrateArgs { mode, entry }))
}

fn execute_cross_crate(parsed: &CrossCrateArgs) -> Result<(String, bool), (u8, String)> {
    match &parsed.mode {
        CrossCrateMode::Batch(n) => {
            let receipts =
                gift_v1_frontend::spine_cross_crate_kernel_bridge::run_cross_crate_differential_batch(
                    CROSS_CRATE_BATCH_SEED,
                    *n,
                )
                .map_err(|err| (1u8, err))?;

            let all_three_engine_bit_exact = receipts
                .iter()
                .all(|r| r.three_engine_bit_exact && r.gfc1_wire_envelope_verified);
            let total_wall2_kernel_proofs: usize = receipts
                .iter()
                .map(|r| r.wall2_kernel_proofs_verified)
                .sum();

            let summary = CrossCrateBatchSummary {
                ok: all_three_engine_bit_exact,
                cases_verified: receipts.len(),
                all_three_engine_bit_exact,
                total_wall2_kernel_proofs,
                receipts,
            };

            let json = serde_json::to_string(&summary).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to serialize cross-crate batch report: {e}"),
                )
            })?;
            Ok((json, all_three_engine_bit_exact))
        }
        CrossCrateMode::SingleFile(file_path) => {
            let source = std::fs::read_to_string(file_path).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to read `{}`: {e}", file_path.display()),
                )
            })?;
            let file_name = file_path.display().to_string();
            let receipt =
                gift_v1_frontend::spine_cross_crate_kernel_bridge::verify_three_engine_cross_crate_closure(
                    "gift_cross_crate",
                    &file_name,
                    &source,
                    &parsed.entry,
                )
                .map_err(|err| (1u8, err))?;

            let passed = receipt.three_engine_bit_exact && receipt.gfc1_wire_envelope_verified;
            let summary = CrossCrateSingleSummary {
                ok: passed,
                program_name: receipt.program_name,
                spine_stages_passed: receipt.spine_stages_passed,
                wall2_kernel_proofs_verified: receipt.wall2_kernel_proofs_verified,
                gfc1_wire_envelope_verified: receipt.gfc1_wire_envelope_verified,
                gift_vm_crate_value: receipt.gift_vm_crate_value,
                spine_vm_value: receipt.spine_vm_value,
                native_rustc_value: receipt.native_rustc_value,
                three_engine_bit_exact: receipt.three_engine_bit_exact,
            };

            let json = serde_json::to_string(&summary).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to serialize cross-crate receipt: {e}"),
                )
            })?;
            Ok((json, passed))
        }
    }
}

fn handle_cross_crate(args: &[String]) -> ExitCode {
    let parsed = match parse_cross_crate_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(CROSS_CRATE_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_cross_crate(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}


fn handle_pareto(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc pareto") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc pareto` does not accept extra positional arguments");
        return ExitCode::from(2);
    }
    match gift_v1_frontend::omega_pareto_proof::run_omega_pareto_dominance_proof() {
        Ok(report) => {
            let json = serde_json::to_string_pretty(&report)
                .unwrap_or_else(|_| "{\"ok\":true}".to_string());
            match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            }
        }
        Err(e) => {
            write_stderr_line(&format!("error: pareto proof failed: {e}"));
            ExitCode::from(1)
        }
    }
}

fn handle_bitwidth(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc bitwidth <file.gift>") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    let Some(file_arg) = args.first() else {
        write_stderr_line("error: missing <file.gift> argument for `giftc bitwidth`");
        return ExitCode::from(2);
    };
    let src = match std::fs::read_to_string(file_arg) {
        Ok(s) => s,
        Err(e) => {
            write_stderr_line(&format!("error: failed to read `{file_arg}`: {e}"));
            return ExitCode::from(1);
        }
    };
    match gift_v1_frontend::omega_stage6_bitwidth_bridge::verify_bitwidth_layout_live_rustc(&src) {
        Ok(report) => {
            let json = serde_json::to_string_pretty(&report)
                .unwrap_or_else(|_| "{\"ok\":true}".to_string());
            match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            }
        }
        Err(e) => {
            write_stderr_line(&format!("error: bitwidth proof failed: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn make_temp_dir(tag: &str) -> PathBuf {
        let id = TEST_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "giftc_phase_d_cli_{tag}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn exit_eq(actual: ExitCode, expected: ExitCode) -> bool {
        format!("{actual:?}") == format!("{expected:?}")
    }

    const SAMPLE_VAULT_GIFT: &str = r#"
module phase_d.vault;

pub design Vault {
    state alice: Int = 1000;
    state bob: Int = 0;

    on Transfer(amt: Int) when alice >= amt {
        alice = alice -? amt;
        bob = bob +? amt;
    }

    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}

pub fn main() -> Int {
    let base: Int = 40;
    base +? 2
}
"#;

    #[test]
    fn help_text_lists_phase_d_subcommands() {
        assert!(HELP_TEXT.contains("workspace <check|build|run>"));
        assert!(HELP_TEXT.contains("audit <file.gift> [--strict]"));
        assert!(HELP_TEXT.contains("multitarget <file.gift> [--out <dir>]"));
        assert!(HELP_TEXT.contains("dst <file.gift> [--seeds <N>] [--steps <M>]"));
        assert!(HELP_TEXT.contains("--ergonomic"));
        assert!(HELP_TEXT.contains("--constitution"));
    }

    #[test]
    fn parse_workspace_spine_args_and_dispatch() {
        let parsed = parse_workspace_spine_args(
            "run",
            &s(&["src/a.gift", "src/b.gift", "--entry", "compute", "--out", "out_dir"]),
        )
        .expect("parse workspace args")
        .expect("expected Some");
        assert_eq!(parsed.mode, "run");
        assert_eq!(
            parsed.inputs,
            vec![PathBuf::from("src/a.gift"), PathBuf::from("src/b.gift")]
        );
        assert_eq!(parsed.entry, "compute");
        assert_eq!(parsed.out_dir, Some(PathBuf::from("out_dir")));

        assert!(parse_workspace_spine_args("check", &s(&["--help"]))
            .expect("help ok")
            .is_none());
        assert!(parse_workspace_spine_args("check", &s(&[])).is_err());
        assert!(parse_workspace_spine_args("build", &s(&["--unknown"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["workspace", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["workspace", "check", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["workspace", "check"])),
            ExitCode::from(2)
        ));
    }

    #[test]
    fn workspace_spine_check_build_run_end_to_end() {
        let tmp = make_temp_dir("workspace");
        let math_path = tmp.join("b_math.gift");
        let app_path = tmp.join("a_app.gift");
        let out_dir = tmp.join("emitted_crate");

        std::fs::write(
            &math_path,
            "module ws_math;\npub fn double_it(x: Int) -> Int { x +? x }\n",
        )
        .expect("write ws_math.gift");
        std::fs::write(
            &app_path,
            "module ws_app;\nuse ws_math.double_it;\npub fn main() -> Int { double_it(21) }\n",
        )
        .expect("write ws_app.gift");

        let check_json = execute_workspace_spine(&WorkspaceSpineArgs {
            mode: "check".to_string(),
            inputs: vec![tmp.clone()],
            entry: "main".to_string(),
            out_dir: None,
        })
        .expect("workspace check ok");
        assert!(check_json.contains("\"topo_order\":[\"ws_math\",\"ws_app\"]"));
        assert!(check_json.contains("\"stages_passed\""));

        let build_json = execute_workspace_spine(&WorkspaceSpineArgs {
            mode: "build".to_string(),
            inputs: vec![tmp.clone()],
            entry: "main".to_string(),
            out_dir: Some(out_dir.clone()),
        })
        .expect("workspace build ok");
        assert!(build_json.contains("\"mode\":\"build\""));
        assert!(out_dir.join("Cargo.toml").is_file());
        assert!(out_dir.join("src").join("lib.rs").is_file());

        let run_json = execute_workspace_spine(&WorkspaceSpineArgs {
            mode: "run".to_string(),
            inputs: vec![app_path, math_path],
            entry: "main".to_string(),
            out_dir: None,
        })
        .expect("workspace run ok");
        assert!(run_json.contains("\"entry\":\"main\""));
        assert!(run_json.contains("42"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_audit_subcommand() {
        let parsed = parse_audit_args(&s(&["vault.gift", "--strict"]))
            .expect("parse audit")
            .expect("expected Some");
        assert_eq!(parsed.file, PathBuf::from("vault.gift"));
        assert!(parsed.strict);

        assert!(parse_audit_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_audit_args(&s(&[])).is_err());
        assert!(parse_audit_args(&s(&["--bogus"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["audit", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["audit"])), ExitCode::from(2)));

        let tmp = make_temp_dir("audit");
        let file = tmp.join("vault.gift");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (json, passed) = execute_audit(&AuditArgs {
            file: file.clone(),
            strict: true,
        })
        .expect("execute audit");
        assert!(passed, "expected 10000 bps strict audit pass: {json}");
        assert!(json.contains("\"quality_score_bps\":10000"));
        assert!(json.contains("\"forbid_unsafe_code\":true"));
        assert!(json.contains("\"repr_c_align_64\":true"));
        assert!(json.contains("\"proof_erasure\""));

        assert!(exit_eq(
            dispatch(&s(&["audit", file.to_str().unwrap(), "--strict"])),
            ExitCode::SUCCESS
        ));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_multitarget_subcommand() {
        let parsed = parse_multitarget_args(&s(&["vault.gift", "--out", "dist"]))
            .expect("parse multitarget")
            .expect("expected Some");
        assert_eq!(parsed.file, PathBuf::from("vault.gift"));
        assert_eq!(parsed.out_dir, Some(PathBuf::from("dist")));

        assert!(parse_multitarget_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_multitarget_args(&s(&[])).is_err());
        assert!(parse_multitarget_args(&s(&["vault.gift", "--out"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["multitarget", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["multitarget"])), ExitCode::from(2)));

        let tmp = make_temp_dir("multitarget");
        let file = tmp.join("vault.gift");
        let out_dir = tmp.join("mt_out");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let json = execute_multitarget(&MultitargetArgs {
            file: file.clone(),
            out_dir: Some(out_dir.clone()),
        })
        .expect("execute multitarget");
        assert!(json.contains("\"wasm32_wasip2_has_world\":true"));
        assert!(json.contains("\"ptr4_within_16kib_budget\":true"));
        assert!(out_dir.join("vault.wit").is_file());
        assert!(out_dir.join("wasm_policy.json").is_file());
        assert!(out_dir.join("no_std.rs").is_file());
        assert!(out_dir.join("openapi.json").is_file());
        assert!(out_dir.join("vault.proto").is_file());
        assert!(out_dir.join("vault.d.ts").is_file());
        assert!(out_dir.join("vault.pyi").is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_dst_subcommand() {
        let parsed = parse_dst_args(&s(&["vault.gift", "--seeds", "8", "--steps", "16"]))
            .expect("parse dst")
            .expect("expected Some");
        assert_eq!(parsed.file, PathBuf::from("vault.gift"));
        assert_eq!(parsed.seeds, 8);
        assert_eq!(parsed.steps, 16);

        assert!(parse_dst_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_dst_args(&s(&[])).is_err());
        assert!(parse_dst_args(&s(&["vault.gift", "--seeds", "abc"])).is_err());
        assert!(parse_dst_args(&s(&["vault.gift", "--steps", "xyz"])).is_err());

        assert!(exit_eq(dispatch(&s(&["dst", "--help"])), ExitCode::SUCCESS));
        assert!(exit_eq(dispatch(&s(&["dst"])), ExitCode::from(2)));

        let tmp = make_temp_dir("dst");
        let file = tmp.join("vault.gift");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (json, held) = execute_dst(&DstArgs {
            file: file.clone(),
            seeds: 4,
            steps: 10,
        })
        .expect("execute dst");
        assert!(held, "expected all DST invariants to hold: {json}");
        assert!(json.contains("\"wall2_static_proof_count\":1"));
        assert!(json.contains("\"total_transitions_executed\":40"));

        assert!(exit_eq(
            dispatch(&s(&[
                "dst",
                file.to_str().unwrap(),
                "--seeds",
                "4",
                "--steps",
                "10"
            ])),
            ExitCode::SUCCESS
        ));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fuzz_help_and_constitution_dispatch() {
        assert!(exit_eq(
            dispatch(&s(&["fuzz", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["fuzz", "--constitution"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn help_text_lists_phase_d_plus_plus_subcommands() {
        assert!(HELP_TEXT.contains("hygiene <dir_or_files...> [--entry <fn>] [--out <dir>]"));
        assert!(HELP_TEXT.contains("self-host"));
    }

    #[test]
    fn parse_and_dispatch_hygiene_subcommand() {
        let parsed = parse_hygiene_args(&s(&[
            "src/a.gift",
            "src/b.gift",
            "--entry",
            "compute",
            "--out",
            "out_dir",
        ]))
        .expect("parse hygiene")
        .expect("expected Some");
        assert_eq!(
            parsed.inputs,
            vec![PathBuf::from("src/a.gift"), PathBuf::from("src/b.gift")]
        );
        assert_eq!(parsed.entry, "compute");
        assert_eq!(parsed.out_dir, Some(PathBuf::from("out_dir")));

        let default_parsed = parse_hygiene_args(&s(&["src/a.gift"]))
            .expect("parse hygiene defaults")
            .expect("expected Some");
        assert_eq!(default_parsed.entry, "main");
        assert_eq!(default_parsed.out_dir, None);

        assert!(parse_hygiene_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_hygiene_args(&s(&[])).is_err());
        assert!(parse_hygiene_args(&s(&["src/a.gift", "--entry"])).is_err());
        assert!(parse_hygiene_args(&s(&["src/a.gift", "--out"])).is_err());
        assert!(parse_hygiene_args(&s(&["--bogus"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["hygiene", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["hygiene"])), ExitCode::from(2)));

        let tmp = make_temp_dir("hygiene");
        let src_dir = tmp.join("ws_src");
        let out_dir = tmp.join("hygienic_out");
        std::fs::create_dir_all(&src_dir).expect("create ws_src");

        std::fs::write(
            src_dir.join("types_lib.gift"),
            r#"
module types_lib;

pub type Tier = Basic | Pro;

pub type LegacyStatus = Archived | Purged;

pub type Invoice = {
    amount: Int,
    tier: Tier,
};

pub type DeadAuditLog = {
    code: Int,
};
"#,
        )
        .expect("write types_lib.gift");

        std::fs::write(
            src_dir.join("math_lib.gift"),
            r#"
module math_lib;

use types_lib.Invoice;
use types_lib.Tier;

fn tier_rate(tier: Tier) -> Int {
    match tier {
        Tier.Basic => 2,
        Tier.Pro => 5,
    }
}

pub fn compute_fee(inv: Invoice) -> Int {
    let rate = tier_rate(inv.tier);
    inv.amount *? rate
}

fn unused_helper(x: Int) -> Int {
    x +? 1
}
"#,
        )
        .expect("write math_lib.gift");

        std::fs::write(
            src_dir.join("app_bin.gift"),
            r#"
module app_bin;

use types_lib.Invoice;
use types_lib.Tier;
use math_lib.compute_fee;

pub fn main() -> Int {
    let scratch = 42;
    let inv = Invoice {
        amount: 100,
        tier: Tier.Pro,
    };
    compute_fee(inv)
}
"#,
        )
        .expect("write app_bin.gift");

        let json = execute_hygiene(&HygieneArgs {
            inputs: vec![src_dir.clone()],
            entry: "main".to_string(),
            out_dir: Some(out_dir.clone()),
        })
        .expect("execute hygiene");

        assert!(json.contains("\"ok\":true"), "json: {json}");
        assert!(json.contains("\"entry_fn\":\"main\""), "json: {json}");
        assert!(
            json.contains("\"reachable_functions\":[\"compute_fee\",\"main\",\"tier_rate\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"pruned_dead_functions\":[\"unused_helper\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"pruned_dead_records\":[\"DeadAuditLog\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"pruned_dead_enums\":[\"LegacyStatus\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"unused_locals_prefixed\":1"),
            "json: {json}"
        );
        assert!(
            json.contains("\"zero_allow_attributes_verified\":true"),
            "json: {json}"
        );

        let cargo_path = out_dir.join("Cargo.toml");
        let lib_path = out_dir.join("src").join("lib.rs");
        assert!(cargo_path.is_file());
        assert!(lib_path.is_file());
        let lib_rs = std::fs::read_to_string(&lib_path).expect("read emitted lib.rs");
        assert!(lib_rs.trim_start().starts_with("#![forbid(unsafe_code)]"));
        assert!(!lib_rs.contains("#[allow("));
        assert!(!lib_rs.contains("#![allow("));
        assert!(!lib_rs.contains("unused_helper"));
        assert!(!lib_rs.contains("DeadAuditLog"));
        assert!(!lib_rs.contains("LegacyStatus"));
        assert!(lib_rs.contains("_scratch"));

        assert!(exit_eq(
            dispatch(&s(&[
                "hygiene",
                src_dir.to_str().unwrap(),
                "--entry",
                "main"
            ])),
            ExitCode::SUCCESS
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_self_host_subcommand() {
        assert!(exit_eq(
            dispatch(&s(&["self-host", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["self-host", "--unknown"])),
            ExitCode::from(2)
        ));

        let (json, passed) = execute_self_host().expect("execute self-host");
        assert!(passed, "expected flagship self-host suite to pass: {json}");
        assert!(json.contains("\"ok\":true"), "json: {json}");
        assert!(
            json.contains("\"positive_programs_verified\":4"),
            "json: {json}"
        );
        assert!(
            json.contains("\"negative_blocks_rejected\":5"),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"01_settlement_engine.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"02_verified_escrow_design.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"03_effectful_audit_pipeline.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"ergonomic_pipeline_showcase.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"quality_score_bps\":10000"),
            "json: {json}"
        );
        assert!(json.contains("\"vm_result\":3970"), "json: {json}");
        assert!(json.contains("\"vm_result\":10000"), "json: {json}");
        assert!(json.contains("\"vm_result\":null"), "json: {json}");
        assert!(json.contains("\"vm_result\":465"), "json: {json}");
        assert!(
            json.contains("\"wall2_designs_verified\":1"),
            "json: {json}"
        );
        assert!(
            json.contains("\"dst_transitions_verified\":5000"),
            "json: {json}"
        );
        assert!(
            json.contains("\"wire_bundle_roundtrip_ok\":true"),
            "json: {json}"
        );

        assert!(exit_eq(
            dispatch(&s(&["self-host"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn help_text_lists_phase_d_plus_plus_plus_subcommands() {
        assert!(HELP_TEXT.contains("perf [--iterations <N>]"));
        assert!(HELP_TEXT.contains("nostd-check <file_or_dir...>"));
    }

    #[test]
    fn parse_and_dispatch_perf_subcommand() {
        let default_parsed = parse_perf_args(&s(&[]))
            .expect("parse default perf")
            .expect("expected Some");
        assert_eq!(default_parsed.iterations, 1_000_000);

        let custom_parsed = parse_perf_args(&s(&["--iterations", "10000"]))
            .expect("parse custom perf")
            .expect("expected Some");
        assert_eq!(custom_parsed.iterations, 10_000);

        assert!(parse_perf_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_perf_args(&s(&["--iterations"])).is_err());
        assert!(parse_perf_args(&s(&["--iterations", "abc"])).is_err());
        assert!(parse_perf_args(&s(&["--bogus"])).is_err());
        assert!(parse_perf_args(&s(&["extra"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["perf", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["perf", "--unknown"])),
            ExitCode::from(2)
        ));

        let (json, passed) = execute_perf(&PerfArgs { iterations: 10_000 })
            .expect("execute perf with 10000 iterations");
        assert!(passed, "expected live perf benchmark to pass: {json}");
        assert!(json.contains("\"ok\":true"), "json: {json}");
        assert!(json.contains("\"iterations_executed\":10000"), "json: {json}");
        assert!(json.contains("\"elapsed_micros\":"), "json: {json}");
        assert!(json.contains("\"state_align_bytes\":64"), "json: {json}");
        assert!(json.contains("\"state_size_bytes\":"), "json: {json}");
        assert!(
            json.contains("\"hot_path_heap_allocations\":0"),
            "json: {json}"
        );
        assert!(
            json.contains("\"initial_conserved_total\":1000000000"),
            "json: {json}"
        );
        assert!(
            json.contains("\"final_conserved_total\":1000000000"),
            "json: {json}"
        );
        assert!(
            json.contains("\"conservation_held_bit_exact\":true"),
            "json: {json}"
        );
        assert!(
            json.contains("\"rustc_zero_warnings\":true"),
            "json: {json}"
        );

        assert!(exit_eq(
            dispatch(&s(&["perf", "--iterations", "10000"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn parse_and_dispatch_nostd_check_subcommand() {
        let single_parsed = parse_nostd_check_args(&s(&["vault.gift"]))
            .expect("parse single nostd-check")
            .expect("expected Some");
        assert_eq!(single_parsed.inputs, vec![PathBuf::from("vault.gift")]);

        let multi_parsed = parse_nostd_check_args(&s(&["src/a.gift", "src/b.gift"]))
            .expect("parse multi nostd-check")
            .expect("expected Some");
        assert_eq!(
            multi_parsed.inputs,
            vec![PathBuf::from("src/a.gift"), PathBuf::from("src/b.gift")]
        );

        assert!(parse_nostd_check_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_nostd_check_args(&s(&[])).is_err());
        assert!(parse_nostd_check_args(&s(&["--bogus"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["nostd-check", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["nostd-check"])), ExitCode::from(2)));

        let tmp = make_temp_dir("nostd_check");
        let single_file = tmp.join("vault.gift");
        std::fs::write(&single_file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (single_json, single_passed) = execute_nostd_check(&NostdCheckArgs {
            inputs: vec![single_file.clone()],
        })
        .expect("execute single-file nostd-check");
        assert!(
            single_passed,
            "expected single-file nostd-check to pass: {single_json}"
        );
        assert!(single_json.contains("\"ok\":true"), "json: {single_json}");
        assert!(
            single_json.contains("\"project_name\":\"gift_nostd_check\""),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"rust0_lib_compiled_clean\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"nostd_lib_compiled_clean\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"forbid_unsafe_verified\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"nostd_attribute_verified\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"max_stack_bytes_ptr4\":"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"within_16kib_stack_budget\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"diagnostics\":[]"),
            "json: {single_json}"
        );

        assert!(exit_eq(
            dispatch(&s(&["nostd-check", single_file.to_str().unwrap()])),
            ExitCode::SUCCESS
        ));

        let ws_dir = tmp.join("ws_nostd");
        std::fs::create_dir_all(&ws_dir).expect("create ws_nostd dir");
        std::fs::write(
            ws_dir.join("math.gift"),
            "module demo.math;
pub fn add_bonus(a: Int, b: Int) -> Int {
    a +? b
}
",
        )
        .expect("write math.gift");
        std::fs::write(
            ws_dir.join("vault.gift"),
            r#"module demo.vault;
design Vault {
    state from_bal: Int = 100;
    state to_bal: Int = 0;
    on Transfer(amt: Int) when from_bal >= amt {
        from_bal = from_bal -? amt;
        to_bal = to_bal +? amt;
    }
    spec conserves from_bal + to_bal;
}
"#,
        )
        .expect("write ws vault.gift");

        let (ws_json, ws_passed) = execute_nostd_check(&NostdCheckArgs {
            inputs: vec![ws_dir.clone()],
        })
        .expect("execute workspace nostd-check");
        assert!(ws_passed, "expected workspace nostd-check to pass: {ws_json}");
        assert!(ws_json.contains("\"ok\":true"), "json: {ws_json}");
        assert!(
            ws_json.contains("\"project_name\":\"gift_nostd_ws\""),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"rust0_lib_compiled_clean\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"nostd_lib_compiled_clean\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"forbid_unsafe_verified\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"nostd_attribute_verified\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"within_16kib_stack_budget\":true"),
            "json: {ws_json}"
        );
        assert!(ws_json.contains("\"diagnostics\":[]"), "json: {ws_json}");

        assert!(exit_eq(
            dispatch(&s(&["nostd-check", ws_dir.to_str().unwrap()])),
            ExitCode::SUCCESS
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn help_text_lists_phase_omega_subcommands() {
        assert!(HELP_TEXT.contains("cross-crate [<file.gift> | --batch <N>] [--entry <fn>]"));
        assert!(HELP_TEXT.contains("--master"));
        assert!(HELP_TEXT.contains("--repro"));
    }

    #[test]
    fn parse_and_dispatch_cross_crate_batch_and_single_file() {
        let default_parsed = parse_cross_crate_args(&s(&[]))
            .expect("parse default cross-crate")
            .expect("expected Some");
        assert_eq!(default_parsed.mode, CrossCrateMode::Batch(5));
        assert_eq!(default_parsed.entry, "main");

        let batch_parsed = parse_cross_crate_args(&s(&["--batch", "3"]))
            .expect("parse batch cross-crate")
            .expect("expected Some");
        assert_eq!(batch_parsed.mode, CrossCrateMode::Batch(3));
        assert_eq!(batch_parsed.entry, "main");

        let single_parsed =
            parse_cross_crate_args(&s(&["vault.gift", "--entry", "settle_total"]))
                .expect("parse single-file cross-crate")
                .expect("expected Some");
        assert_eq!(
            single_parsed.mode,
            CrossCrateMode::SingleFile(PathBuf::from("vault.gift"))
        );
        assert_eq!(single_parsed.entry, "settle_total");

        assert!(parse_cross_crate_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_cross_crate_args(&s(&["vault.gift", "--batch", "3"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--batch"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--batch", "abc"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--entry"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--bogus"])).is_err());
        assert!(parse_cross_crate_args(&s(&["a.gift", "b.gift"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["cross-crate", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["cross-crate", "--unknown"])),
            ExitCode::from(2)
        ));

        let (batch_json, batch_passed) = execute_cross_crate(&CrossCrateArgs {
            mode: CrossCrateMode::Batch(3),
            entry: "main".to_string(),
        })
        .expect("execute cross-crate --batch 3");
        assert!(
            batch_passed,
            "expected cross-crate batch 3 to pass: {batch_json}"
        );
        assert!(batch_json.contains("\"ok\":true"), "json: {batch_json}");
        assert!(
            batch_json.contains("\"cases_verified\":3"),
            "json: {batch_json}"
        );
        assert!(
            batch_json.contains("\"all_three_engine_bit_exact\":true"),
            "json: {batch_json}"
        );
        assert!(
            batch_json.contains("\"total_wall2_kernel_proofs\":3"),
            "json: {batch_json}"
        );
        assert!(batch_json.contains("\"receipts\":["), "json: {batch_json}");

        assert!(exit_eq(
            dispatch(&s(&["cross-crate", "--batch", "3"])),
            ExitCode::SUCCESS
        ));

        let tmp = make_temp_dir("cross_crate");
        let file = tmp.join("vault.gift");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (single_json, single_passed) = execute_cross_crate(&CrossCrateArgs {
            mode: CrossCrateMode::SingleFile(file.clone()),
            entry: "main".to_string(),
        })
        .expect("execute single-file cross-crate");
        assert!(
            single_passed,
            "expected single-file cross-crate to pass: {single_json}"
        );
        assert!(single_json.contains("\"ok\":true"), "json: {single_json}");
        assert!(
            single_json.contains("\"three_engine_bit_exact\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"gift_vm_crate_value\":42"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"spine_vm_value\":42"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"native_rustc_value\":42"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"wall2_kernel_proofs_verified\":1"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"gfc1_wire_envelope_verified\":true"),
            "json: {single_json}"
        );

        assert!(exit_eq(
            dispatch(&s(&[
                "cross-crate",
                file.to_str().unwrap(),
                "--entry",
                "main"
            ])),
            ExitCode::SUCCESS
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fuzz_master_and_repro_dispatch() {
        assert_eq!(parse_u64_seed("42").expect("decimal seed"), 42);
        assert_eq!(
            parse_u64_seed("0xD68_CC01").expect("hex seed"),
            0xD68_CC01
        );
        assert!(parse_u64_seed("not_a_seed").is_err());

        let (master_json, master_ok) = run_fuzz_master(0xD68_CC01, 2);
        assert!(master_ok, "expected fuzz --master to pass: {master_json}");
        assert!(master_json.contains("\"ok\":true"), "json: {master_json}");
        assert!(
            master_json.contains("\"mode\":\"master\""),
            "json: {master_json}"
        );
        assert!(
            master_json.contains("\"suites_run\":11"),
            "json: {master_json}"
        );

        assert!(exit_eq(
            dispatch(&s(&[
                "fuzz",
                "--master",
                "--cases",
                "2",
                "--seed",
                "0xD68_CC01"
            ])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["fuzz", "--repro", "0x2026_1125"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn parse_and_dispatch_unified_cli_without_omega_split_end_to_end() {
        // Retire `giftc omega` split command (unknown command exit 2)
        assert_eq!(dispatch(&s(&["omega", "pareto"])), ExitCode::from(2));
        assert_eq!(dispatch(&s(&["pareto"])), ExitCode::SUCCESS);

        let dir = std::env::temp_dir().join("giftc_unified_cli_e2e_test");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("vault.gift");
        std::fs::write(
            &f,
            "Vault {\n  buyer = 100\n  seller = 0\n  always 0 <= buyer && buyer <= 1000\n  always 0 <= seller && seller <= 1000\n  keep buyer + seller\n}\n\nmain() = 42\n",
        )
        .expect("write unified gift file");
        let fp = f.to_string_lossy().to_string();
        let build_out = dir.join("built_crate");
        assert_eq!(dispatch(&s(&["check", &fp])), ExitCode::SUCCESS);
        assert_eq!(
            dispatch(&s(&["build", &fp, "--out", build_out.to_str().unwrap()])),
            ExitCode::SUCCESS
        );
        assert_eq!(dispatch(&s(&["run", &fp])), ExitCode::SUCCESS);
        assert_eq!(dispatch(&s(&["fmt", &fp])), ExitCode::SUCCESS);
        assert_eq!(dispatch(&s(&["test", &fp, "--seeds", "8"])), ExitCode::SUCCESS);

        let rgba = dir.join("rgba.gift");
        std::fs::write(
            &rgba,
            "RGBA:\n  r = 255\n  g = 128\n  b = 64\n  a = 255\n  always 0 <= r && r < 256\n  always 0 <= g && g < 256\n  always 0 <= b && b < 256\n  always 0 <= a && a < 256\n",
        )
        .expect("write rgba file");
        let rp = rgba.to_string_lossy().to_string();
        assert_eq!(dispatch(&s(&["bitwidth", &rp])), ExitCode::SUCCESS);

        // Legacy 30-keyword IR rejected by default and accepted with `--legacy-ir`
        let leg = dir.join("legacy.gift");
        std::fs::write(&leg, "module legacy;\npub fn main() -> Int { return 7; }\n").unwrap();
        let lp = leg.to_string_lossy().to_string();
        assert_eq!(dispatch(&s(&["check", &lp])), ExitCode::FAILURE);
        assert_eq!(dispatch(&s(&["check", &lp, "--legacy-ir"])), ExitCode::SUCCESS);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
