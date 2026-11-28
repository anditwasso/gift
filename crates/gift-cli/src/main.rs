// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)
// @spec(ADR-072) P-1 zero-overload 22-keyword surface, 4-layer zero-drift SSOT & 4-stage closed-loop pipeline
// @spec(ADR-073) Lexicographic constrained Pareto & EB-1/EB-2/EB-3 edge boundary locks

//! `giftc`: Gift compiler CLI (0.1.0), verifier, formatter, doc generator,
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
use gift_cli::cli_envelope::{CliDiagnosticEntry, GiftCliJsonEnvelope, GiftExitCode};
use gift_cli::{
    DEFAULT_FUEL, GIFTC_VERSION, cmd_bindgen, cmd_build, cmd_build_workspace, cmd_check,
    cmd_check_deep, cmd_doc, cmd_docs_sync, cmd_doctor, cmd_fmt, cmd_project, cmd_repro, cmd_run,
    cmd_test_dst, cmd_verify_gfc1, cmd_workspace, server,
};
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;

#[path = "cmd/feedback_loop_cmds.rs"]
mod feedback_loop_cmds;

const HELP_TEXT: &str = "\
giftc 0.1.0

USAGE:
    giftc <COMMAND> [OPTIONS]

COMMANDS:
    check <file.gift> [--json] [--llm-compact]  Type/lower-check a Gift file (surface auto-detected)
    run <file.gift> [--fuel <N>]    Execute `fn main` under an explicit fuel budget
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
    nostd-check <file_or_dir...>                Verify live rustc Rust-0 & #![no_std] target-derived stack bound (<= thread_stack/4)
    cross-crate [<file.gift> | --batch <N>] [--entry <fn>]
                                                Verify 3-engine cross-crate closure (gift-vm == spine_vm == rustc -O3)
    bitwidth <file.gift>                        Synthesize N-ary tight Rust bitwidths & compile live with rustc
    pareto <file.gift> | --self-test            Run proof-level Pareto P-1 dominance checks
    lsp                                         Start JSON-RPC 2.0 stdio Language Server
    migrate <file.gift>                         Check P-1 canonical surface & emit single-brace formatted source
    smt-verify [<q.smt2>] [--alethe <p>] [--solver z3|cvc5] [--in-memory] [--json]
                                                Run SMT/Alethe-to-GFC1 Wall 2 certificate verification
    pkg-resolve [<gift.lock>] [--pkg-dir <d>] [--demo] [--json]
                                                Verify gift.lock v2, PubGrub resolution & Zero-RCE sandbox
    dst-1000 [--seeds <N>] [--steps <M>] [--nodes <K>] [--json]
                                                Run 1000-seed deterministic fault-injection harness
    eval-50 [<manifest.json>] [--json]          Validate 50-task Gift-Eval-50 benchmark manifest
    p1-canonical <file.gift> | --inline <src> [--json]
                                                Check source via canonical P-1 frontend with diagnostics
    explain <E-CODE> | --list [--json]          Explain a Gift diagnostic error code with fix guidance
    compose-root [<gift.toml>] [--profile <p>] [--out <dir>] [--json]
                                                Validate gift.toml & emit .gift-build Cargo.toml + host_bind.rs
    emit-targets <file.gift> [--out <dir>] [--json]
                                                Emit #![no_std], Wasm .wit & TS/Py/Go SDKs in one pass
    replay <trace.gftrec01.json> [--seek <N>] [--until-fault] [--json]
                                                Deterministically rewind & replay GFTREC01 production trace
    p1-atlas <file.gift> [--out <dir>] [--json] Project P-1 source into 24 engineering diagrams & HTML Atlas
    lift --from <rust|sql|openapi|proto> [--module <name>] <file>
                                                Lift legacy Rust/SQL/OpenAPI/Protobuf to Gift skeleton
    dev-fast [--os <linux|macos|windows>] [--target <triple>]
                                                Emit <50ms Cranelift + fast-linker Cargo dev config
    test-doc <file.gift|file.md>                Extract executable doc-test blocks from Gift/Markdown
    fix-edition --from <2026|2029> --to <2029|2032> <file.gift>
                                                Run lossless CST multi-edition source migration
    ai-skeleton [--max-tokens <N>] <file.gift>  Emit token-bounded AI symbol & contract skeleton
    mutation-gate <mutants.json> [--spec <spec.json>] [--print-policy]
                                                Evaluate TCB targeted mutation testing gate
    eject-workspace [--name <project>] [--effect <name>]... [--out <dir>]
                                                Emit zero-vendor-lock-in 3-zone Rust 2024 Cargo workspace
    lift-repo <repo_dir> [--out <dir>] [--json] Lift a legacy repository into a Gift workspace
    compare-repo <corpus_json> [--json]         Run differential shadow verification over a corpus
    remap-trace --map <smap.json> [--flamegraph] <trace>  Remap runtime trace/flamegraph to Gift spans
    smt-check --query <spec.json> [--backend <z3|cvc5|alt-ergo>] [--response <stdout.txt>] [--json]
                                                Emit SMT query or verify solver response
    holes-triage <holes.json> [--top <N>] [--json]  Rank lifted decide holes by risk, fan-in & heat
    sync-upstream <manifest.json> [--out-lock <p>] [--json]  3-way semantic merge with gift-lift.lock.json
    feedback-ingest <event.json> [--out-dir <dir>] [--json]
                                                Ingest production feedback JSON into minimal .gift regression & patch
    spec-trace <file.gift> [--json]             Build requirement -> constraint -> decide hole traceability matrix
    evidence-gate <file.gift> [--zone-a-min <draft|guarded|dst|proven>] [--json]
                                                Evaluate Zone A/B/C release evidence & zero-hole gate

FLAGS:
    -V, --version                               Print version information and exit
    -h, --help                                  Print this help message and exit";

fn exit_from_i32(code: i32) -> ExitCode {
    match code {
        0 => GiftExitCode::Ok.to_exit_code(),
        2 => GiftExitCode::UsageOrIo.to_exit_code(),
        _ => GiftExitCode::Failure.to_exit_code(),
    }
}

fn exit_from_u8(code: u8) -> ExitCode {
    match code {
        0 => GiftExitCode::Ok.to_exit_code(),
        2 => GiftExitCode::UsageOrIo.to_exit_code(),
        _ => GiftExitCode::Failure.to_exit_code(),
    }
}

fn write_stdout_line(text: &str) -> Result<(), ExitCode> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}").map_err(|_| GiftExitCode::UsageOrIo.to_exit_code())
}

fn write_stderr_line(text: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{text}");
}

fn wrap_json_envelope_ok<T: serde::Serialize>(
    command: &str,
    data: T,
) -> Result<String, (u8, String)> {
    GiftCliJsonEnvelope::ok_json(command, data)
        .to_canonical_json()
        .map_err(|e| {
            (
                GiftExitCode::UsageOrIo as u8,
                format!("E-CLI-JSON: failed to serialize `{command}` envelope: {e}"),
            )
        })
}

fn wrap_json_envelope_err<T: serde::Serialize>(
    command: &str,
    data: T,
    diagnostics: Vec<CliDiagnosticEntry>,
) -> Result<String, (u8, String)> {
    GiftCliJsonEnvelope::err_json(command, data, diagnostics)
        .to_canonical_json()
        .map_err(|e| {
            (
                GiftExitCode::UsageOrIo as u8,
                format!("E-CLI-JSON: failed to serialize `{command}` error envelope: {e}"),
            )
        })
}

fn wrap_raw_json_str_envelope(command: &str, ok: bool, raw_json: &str) -> String {
    let data = serde_json::from_str::<serde_json::Value>(raw_json)
        .unwrap_or_else(|_| serde_json::Value::String(raw_json.to_owned()));
    let envelope = if ok {
        GiftCliJsonEnvelope::ok_json(command, data)
    } else {
        GiftCliJsonEnvelope::err_json(
            command,
            data,
            vec![CliDiagnosticEntry::new(
                "E-CLI-FAILED",
                "error",
                format!("`{command}` reported failure"),
            )],
        )
    };
    envelope
        .to_canonical_json()
        .unwrap_or_else(|_| raw_json.to_owned())
}

fn dispatch(args: &[String]) -> ExitCode {
    let Some(first) = args.first().map(String::as_str) else {
        write_stderr_line(HELP_TEXT);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };

    match first {
        "-h" | "--help" | "help" => match write_stdout_line(HELP_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "-V" | "--version" | "version" => match write_stdout_line(GIFTC_VERSION) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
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
        "smt-verify" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_smt_verify(&args[1..])),
        "pkg-resolve" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_pkg_resolve(&args[1..])),
        "dst-1000" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_dst_1000(&args[1..])),
        "eval-50" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_eval_50(&args[1..])),
        "p1-canonical" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_p1_canonical(&args[1..])),
        "explain" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_explain(&args[1..])),
        "compose-root" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_compose_root(
            &args[1..],
        )),
        "emit-targets" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_emit_targets(
            &args[1..],
        )),
        "replay" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_replay(&args[1..])),
        "p1-atlas" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_p1_atlas(&args[1..])),
        "lift" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_lift(&args[1..])),
        "dev-fast" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_dev_fast(&args[1..])),
        "test-doc" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_test_doc(&args[1..])),
        "fix-edition" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_fix_edition(&args[1..])),
        "ai-skeleton" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_ai_skeleton(&args[1..])),
        "mutation-gate" => {
            exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_mutation_gate(&args[1..]))
        }
        "eject-workspace" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_eject_workspace(
            &args[1..],
        )),
        "lift-repo" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_lift_repo(&args[1..])),
        "compare-repo" => {
            exit_from_i32(gift_cli::interop_lifter_cmds::cmd_compare_repo(&args[1..]))
        }
        "remap-trace" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_remap_trace(&args[1..])),
        "smt-check" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_smt_check(&args[1..])),
        "holes-triage" => {
            exit_from_i32(gift_cli::interop_lifter_cmds::cmd_holes_triage(&args[1..]))
        }
        "sync-upstream" => {
            exit_from_i32(gift_cli::interop_lifter_cmds::cmd_sync_upstream(&args[1..]))
        }
        "feedback-ingest" => exit_from_i32(feedback_loop_cmds::cmd_feedback_ingest(&args[1..])),
        "spec-trace" => exit_from_i32(feedback_loop_cmds::cmd_spec_trace(&args[1..])),
        "evidence-gate" => exit_from_i32(feedback_loop_cmds::cmd_evidence_gate(&args[1..])),
        other => {
            write_stderr_line(&format!("error: unknown command `{other}`\n\n{HELP_TEXT}"));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn handle_migrate(args: &[String]) -> ExitCode {
    if args.is_empty() {
        write_stderr_line(
            "Usage: giftc migrate <file.gift>  # Canonical P-1 surface check & single-brace formatting",
        );
        return GiftExitCode::UsageOrIo.to_exit_code();
    }
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line(
            "Usage: giftc migrate <file.gift>  # Canonical P-1 surface check & single-brace formatting",
        ) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
    }
    if args.len() != 1 || args[0].starts_with('-') {
        write_stderr_line("error: `giftc migrate` expects exactly one <file.gift> argument");
        return GiftExitCode::UsageOrIo.to_exit_code();
    }
    let path = &args[0];
    match std::fs::read_to_string(path) {
        Ok(src) => {
            let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
            match frontend.parse_p1_cst(&src) {
                Ok(_) => match write_stdout_line(&gift_cli::format_source(&src)) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                },
                Err(errs) => {
                    write_stderr_line(&format!("E-MIGRATE-FAILED: {}", errs.join("; ")));
                    GiftExitCode::Failure.to_exit_code()
                }
            }
        }
        Err(e) => {
            write_stderr_line(&format!("E-IO-READ: {path}: {e}"));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

include!("cmd/core_cmds.rs");
include!("cmd/workspace_cmds.rs");
include!("cmd/spine_fuzz_cmds.rs");
include!("cmd/audit_ops_cmds.rs");
include!("cmd/cli_unit_tests.rs");
