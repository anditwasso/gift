#![forbid(unsafe_code)]
// @spec(SPEC-M5)
// @spec(ADR-072) P-1 zero-overload 22-keyword surface, 4-layer zero-drift SSOT & 4-stage closed-loop pipeline
// @spec(ADR-073) Lexicographic constrained Pareto & EB-1/EB-2/EB-3 edge boundary locks

//! `giftc`: Unified Pure Unified Gift v1.0 compiler, verifier, formatter, doc generator,
//! DST runner, workspace manager, engineering graph projector, Phase D quality auditor,
//! multi-target emitter, and JSON-RPC 2.0 LSP CLI.
//!
//! Traceability: governed by `SPEC-M5`, `ADR-072` (P-1 zero-overload `16+4+2` surface,
//! 4-layer zero-drift SSOT, 4-stage closed-loop pipeline) and `ADR-073` (EB-1 `< 450`-token
//! `llms.txt` + 1-step JSON repair, EB-2 3-zone hybrid self-hosting, EB-3 phased cutlines).

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

// @spec(SPEC-M5)
use gift_cli::{
    DEFAULT_FUEL, GIFTC_VERSION, cmd_bindgen, cmd_build, cmd_build_workspace, cmd_check,
    cmd_check_deep, cmd_doc, cmd_docs_sync, cmd_doctor, cmd_fmt, cmd_project, cmd_repro, cmd_run,
    cmd_test_dst, cmd_verify_gfc1, cmd_workspace, server,
};
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;

const HELP_TEXT: &str = "\
giftc 0.1.0 (Pure Unified Gift v1.0)

USAGE:
    giftc <COMMAND> [OPTIONS]

COMMANDS:
    check <file.gift> [--json]      Type/lower-check a Gift file (surface auto-detected)
    run <file.gift> [--fuel <N>]    Execute `decide main` under an explicit fuel budget
    build <file.gift> [--out <dir>] Lower Gift to a #![forbid(unsafe_code)] Rust-0 crate
    verify <proof.gfc1.json>                    Verify a GFC1 v2 proof DAG with the Wall 2 kernel
    doctor                                      Run live self-checks across all core Gift crates
    fmt <file.gift> [--check]       Format a Gift file canonically, preserving comments
    doc <file.gift> [--out <dir> | -o <dir>]    Generate deterministic Markdown + HTML API docs
    test <file.gift> [--seeds <N>]  Run deterministic simulation testing (DST) suite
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
        "lift" => ExitCode::from(gift_cli::wave_z_cmds::cmd_lift(&args[1..]) as u8),
        "dev-fast" => ExitCode::from(gift_cli::wave_z_cmds::cmd_dev_fast(&args[1..]) as u8),
        "test-doc" => ExitCode::from(gift_cli::wave_z_cmds::cmd_test_doc(&args[1..]) as u8),
        "fix-edition" => ExitCode::from(gift_cli::wave_z_cmds::cmd_fix_edition(&args[1..]) as u8),
        "ai-skeleton" => ExitCode::from(gift_cli::wave_z_cmds::cmd_ai_skeleton(&args[1..]) as u8),
        "mutation-gate" => ExitCode::from(gift_cli::wave_z_cmds::cmd_mutation_gate(&args[1..]) as u8),
        other => {
            write_stderr_line(&format!("error: unknown command `{other}`\n\n{HELP_TEXT}"));
            ExitCode::from(2)
        }
    }
}


fn handle_migrate(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        let _ = write_stdout_line("Usage: giftc migrate <file.gift>  # Canonical P-1 surface check & single-brace formatting");
        return ExitCode::SUCCESS;
    }
    let path = &args[0];
    match std::fs::read_to_string(path) {
        Ok(src) => {
            let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
            match frontend.parse_p1_cst(&src) {
                Ok(_) => match write_stdout_line(&gift_cli::format_source(&src)) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                },
                Err(errs) => {
                    write_stderr_line(&format!("E-MIGRATE-FAILED: {}", errs.join("; ")));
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


include!("cmd/core_cmds.rs");
include!("cmd/workspace_cmds.rs");
include!("cmd/spine_fuzz_cmds.rs");
include!("cmd/audit_ops_cmds.rs");
include!("cmd/cli_unit_tests.rs");
