// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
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
    cmd_check_deep, cmd_doc, cmd_docs_sync, cmd_doctor, cmd_fmt, cmd_project, cmd_repro,
    cmd_test_dst, cmd_verify_gfc1, cmd_workspace, server,
};
use gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_IO_READ;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;

use gift_cli::debug;
#[path = "tools/async_runtime.rs"]
mod async_runtime;
#[path = "tools/clap_schema.rs"]
mod clap_schema;
#[path = "cmd/feedback_loop_cmds.rs"]
mod feedback_loop_cmds;
#[cfg(feature = "sota-wheels")]
#[path = "tools/miette_diag.rs"]
mod miette_diag;
use gift_cli::repl;
#[path = "cmd/scaffold_cmds.rs"]
mod scaffold_cmds;
#[path = "cmd/watch_cmds.rs"]
mod watch_cmds;

const HELP_TEXT: &str = "\
giftc 0.1.0

USAGE:
    giftc <COMMAND> [OPTIONS]

EVERYDAY COMMANDS:
    new <name> [--template <app|lib|service|embedded|wasm>]
                                                Create a new Gift project directory
    init [--template <app|lib|service|embedded|wasm>]
                                                Initialize a Gift project in the current directory
    check <file.gift> [--json] [--llm-compact]  Type/lower-check a Gift file (surface auto-detected)
    run <file.gift> [--fuel <N>] [--allow-*]    Execute `fn main` under fuel & capability policy
    build <file.gift> [--out <dir>]             Lower Gift to a #![forbid(unsafe_code)] Rust-0 crate
    test <file.gift> [--seeds <N>]              Run deterministic simulation testing (DST) suite
    watch [<dir>] [--once] [--json]             Incrementally watch and check modified .gift files
    repl [--fuel <N>] [--seed <S>]              Start interactive Gift REPL
    debug [OPTIONS] [<file.gift>]               Launch DAP 1.68 / GFTREC01 time-travel debugger
    fmt <file.gift> [--check]                   Format a Gift file canonically, preserving comments
    doc <file.gift> [--out <dir> | -o <dir>]    Generate deterministic Markdown + HTML API docs
    lsp                                         Start JSON-RPC 2.0 stdio Language Server

SPECIALIST NAMESPACES:
    pkg <subcommand> [OPTIONS]                  Package lockfile, PubGrub resolution & sandbox
    ops <subcommand> [OPTIONS]                  Verification, audit, DST, replay & release gates
    graph <subcommand> [OPTIONS]                Architecture graphs, atlas, docs-sync & SDK bindgen
    dev <subcommand> [OPTIONS]                  Compiler spine, fuzzers, lifters, LSP & migration

FLAGS:
    -V, --version                               Print version information and exit
    -h, --help                                  Print this help message and exit
    --help-all                                  Print all 58 subcommands & legacy aliases

Run 'giftc --help-all' to see all 58 subcommands & legacy aliases.";

const HELP_ALL_TEXT: &str = "\
giftc 0.1.0 — Full Subcommand Reference (58 subcommands & legacy aliases)

USAGE:
    giftc <COMMAND> [OPTIONS]

EVERYDAY COMMANDS:
    new <name> [--template <app|lib|service|embedded|wasm>]
                                                Create a new Gift project directory
    init [--template <app|lib|service|embedded|wasm>]
                                                Initialize a Gift project in the current directory
    check <file.gift> [--json] [--llm-compact]  Type/lower-check a Gift file (surface auto-detected)
    run <file.gift> [--fuel <N>] [--allow-*]    Execute `fn main` under fuel & capability policy
    build <file.gift> [--out <dir>]             Lower Gift to a #![forbid(unsafe_code)] Rust-0 crate
    test <file.gift> [--seeds <N>]              Run deterministic simulation testing (DST) suite
    watch [<dir>] [--once] [--json]             Incrementally watch and check modified .gift files
    repl [--fuel <N>] [--seed <S>]              Start interactive Gift REPL
    debug [OPTIONS] [<file.gift>]               Launch DAP 1.68 / GFTREC01 time-travel debugger
    fmt <file.gift> [--check]                   Format a Gift file canonically, preserving comments
    doc <file.gift> [--out <dir> | -o <dir>]    Generate deterministic Markdown + HTML API docs
    lsp                                         Start JSON-RPC 2.0 stdio Language Server

SPECIALIST NAMESPACES:
    pkg <subcommand> [OPTIONS]                  Package lockfile, PubGrub resolution & sandbox
    ops <subcommand> [OPTIONS]                  Verification, audit, DST, replay & release gates
    graph <subcommand> [OPTIONS]                Architecture graphs, atlas, docs-sync & SDK bindgen
    dev <subcommand> [OPTIONS]                  Compiler spine, fuzzers, lifters, LSP & migration

ALL SPECIALIST SUBCOMMANDS & LEGACY ALIASES:
    verify <proof.gfc1.json>                    Verify a GFC1 v2 proof DAG with the Wall 2 kernel
    doctor                                      Run live self-checks across all core Gift crates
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
    eject-workspace --source <file> --out <dir> [--lib]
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
    -h, --help                                  Print concise everyday help and exit
    --help-all                                  Print all 58 subcommands & legacy aliases and exit";

const PKG_HELP_TEXT: &str = "\
USAGE:
    giftc pkg <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
    resolve [<gift.lock>] [--pkg-dir <d>] [--demo] [--json]
                                                Verify gift.lock v2, PubGrub resolution & Zero-RCE sandbox";

const OPS_HELP_TEXT: &str = "\
USAGE:
    giftc ops <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
    verify | doctor | repro | audit | dst | dst-1000 | smt-verify | smt-check |
    replay | remap-trace | feedback-ingest | spec-trace | evidence-gate |
    mutation-gate | compose-root | emit-targets | multitarget | eject-workspace |
    sync-upstream";

const GRAPH_HELP_TEXT: &str = "\
USAGE:
    giftc graph <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
    project | p1-atlas | docs-sync | bindgen | ai-skeleton | explain | spec-trace";

const DEV_HELP_TEXT: &str = "\
USAGE:
    giftc dev <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
    spine | fuzz | hygiene | self-host | perf | nostd-check | cross-crate |
    bitwidth | pareto | lsp | migrate | eval-50 | p1-canonical | lift |
    lift-repo | compare-repo | holes-triage | dev-fast | test-doc | fix-edition";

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
                format!("{ERR_CLI_JSON}: failed to serialize `{command}` envelope: {e}"),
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
                format!("{ERR_CLI_JSON}: failed to serialize `{command}` error envelope: {e}"),
            )
        })
}

const ERR_CLI_FAILED: &str = "E-CLI-FAILED";
const ERR_CLI_JSON: &str = "E-CLI-JSON";
const ERR_MIGRATE_FAILED: &str = "E-MIGRATE-FAILED";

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
                ERR_CLI_FAILED,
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
    let Some((first, rest)) = args.split_first() else {
        write_stderr_line(HELP_TEXT);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };

    match first.as_str() {
        "-h" | "--help" | "help" => match write_stdout_line(HELP_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "--help-all" => match write_stdout_line(HELP_ALL_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "-V" | "--version" | "version" => match write_stdout_line(GIFTC_VERSION) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "--cli-schema" | "cli-schema" => handle_cli_schema(rest),
        "new" => scaffold_cmds::cmd_new(rest),
        "init" => scaffold_cmds::cmd_init(rest),
        "watch" => watch_cmds::cmd_watch(rest),
        "repl" => repl::cmd_repl(rest),
        "debug" => debug::cmd_debug(rest),
        "pkg" => handle_pkg(rest),
        "ops" => handle_ops(rest),
        "graph" => handle_graph(rest),
        "dev" => handle_dev(rest),
        "check" => handle_check(rest),
        "run" => handle_run(rest),
        "build" => handle_build(rest),
        "verify" => handle_verify(rest),
        "doctor" => handle_doctor(rest),
        "fmt" => handle_fmt(rest),
        "doc" => handle_doc(rest),
        "test" => handle_test(rest),
        "workspace" => handle_workspace(rest),
        "repro" => handle_repro(rest),
        "project" => handle_project(rest),
        "bindgen" => handle_bindgen(rest),
        "docs-sync" => handle_docs_sync(rest),
        "spine" => handle_spine(rest),
        "fuzz" => handle_fuzz(rest),
        "audit" => handle_audit(rest),
        "multitarget" => handle_multitarget(rest),
        "dst" => handle_dst(rest),
        "hygiene" => handle_hygiene(rest),
        "self-host" => handle_self_host(rest),
        "perf" => handle_perf(rest),
        "nostd-check" => handle_nostd_check(rest),
        "cross-crate" => handle_cross_crate(rest),
        "bitwidth" => handle_bitwidth(rest),
        "pareto" => handle_pareto(rest),
        "lsp" => handle_lsp(rest),
        "migrate" => handle_migrate(rest),
        "smt-verify" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_smt_verify(rest)),
        "pkg-resolve" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_pkg_resolve(rest)),
        "dst-1000" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_dst_1000(rest)),
        "eval-50" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_eval_50(rest)),
        "p1-canonical" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_p1_canonical(rest)),
        "explain" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_explain(rest)),
        "compose-root" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_compose_root(rest)),
        "emit-targets" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_emit_targets(rest)),
        "replay" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_replay(rest)),
        "p1-atlas" => exit_from_i32(gift_cli::projection_replay_cmds::cmd_p1_atlas(rest)),
        "lift" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_lift(rest)),
        "dev-fast" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_dev_fast(rest)),
        "test-doc" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_test_doc(rest)),
        "fix-edition" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_fix_edition(rest)),
        "ai-skeleton" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_ai_skeleton(rest)),
        "mutation-gate" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_mutation_gate(rest)),
        "eject-workspace" => exit_from_i32(gift_cli::ecosystem_ops_cmds::cmd_eject_workspace(rest)),
        "lift-repo" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_lift_repo(rest)),
        "compare-repo" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_compare_repo(rest)),
        "remap-trace" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_remap_trace(rest)),
        "smt-check" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_smt_check(rest)),
        "holes-triage" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_holes_triage(rest)),
        "sync-upstream" => exit_from_i32(gift_cli::interop_lifter_cmds::cmd_sync_upstream(rest)),
        "feedback-ingest" => exit_from_i32(feedback_loop_cmds::cmd_feedback_ingest(rest)),
        "spec-trace" => exit_from_i32(feedback_loop_cmds::cmd_spec_trace(rest)),
        "evidence-gate" => exit_from_i32(feedback_loop_cmds::cmd_evidence_gate(rest)),
        other => {
            write_stderr_line(&format!("error: unknown command `{other}`\n\n{HELP_TEXT}"));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn handle_pkg(args: &[String]) -> ExitCode {
    let Some((sub, rest)) = args.split_first() else {
        write_stderr_line(PKG_HELP_TEXT);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    match sub.as_str() {
        "-h" | "--help" | "help" => match write_stdout_line(PKG_HELP_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "resolve" => exit_from_i32(gift_cli::verify_pkg_cmds::cmd_pkg_resolve(rest)),
        other => {
            write_stderr_line(&format!(
                "error: unknown `giftc pkg` subcommand `{other}`\n\n{PKG_HELP_TEXT}"
            ));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn handle_ops(args: &[String]) -> ExitCode {
    let Some((sub, _)) = args.split_first() else {
        write_stderr_line(OPS_HELP_TEXT);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    match sub.as_str() {
        "-h" | "--help" | "help" => match write_stdout_line(OPS_HELP_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "verify" | "doctor" | "repro" | "audit" | "dst" | "dst-1000" | "smt-verify"
        | "smt-check" | "replay" | "remap-trace" | "feedback-ingest" | "spec-trace"
        | "evidence-gate" | "mutation-gate" | "compose-root" | "emit-targets" | "multitarget"
        | "eject-workspace" | "sync-upstream" => dispatch(args),
        other => {
            write_stderr_line(&format!(
                "error: unknown `giftc ops` subcommand `{other}`\n\n{OPS_HELP_TEXT}"
            ));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn handle_graph(args: &[String]) -> ExitCode {
    let Some((sub, _)) = args.split_first() else {
        write_stderr_line(GRAPH_HELP_TEXT);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    match sub.as_str() {
        "-h" | "--help" | "help" => match write_stdout_line(GRAPH_HELP_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "project" | "p1-atlas" | "docs-sync" | "bindgen" | "ai-skeleton" | "explain"
        | "spec-trace" => dispatch(args),
        other => {
            write_stderr_line(&format!(
                "error: unknown `giftc graph` subcommand `{other}`\n\n{GRAPH_HELP_TEXT}"
            ));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn handle_dev(args: &[String]) -> ExitCode {
    let Some((sub, _)) = args.split_first() else {
        write_stderr_line(DEV_HELP_TEXT);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    match sub.as_str() {
        "-h" | "--help" | "help" => match write_stdout_line(DEV_HELP_TEXT) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        "spine" | "fuzz" | "hygiene" | "self-host" | "perf" | "nostd-check" | "cross-crate"
        | "bitwidth" | "pareto" | "lsp" | "migrate" | "eval-50" | "p1-canonical" | "lift"
        | "lift-repo" | "compare-repo" | "holes-triage" | "dev-fast" | "test-doc"
        | "fix-edition" => dispatch(args),
        other => {
            write_stderr_line(&format!(
                "error: unknown `giftc dev` subcommand `{other}`\n\n{DEV_HELP_TEXT}"
            ));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn handle_cli_schema(args: &[String]) -> ExitCode {
    let schema_cmd = clap_schema::build_giftc_command();
    let schema_name = schema_cmd.get_name().to_string();
    let schema_consistent = clap_schema::verify_schema_consistency();
    let manifest = clap_schema::render_subcommand_completion_manifest();

    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let validated_path = if borrowed.is_empty() {
        Ok(Vec::new())
    } else {
        clap_schema::validate_invocation(&borrowed)
    };

    let bridge = match async_runtime::GiftAsyncBridge::new_current_thread() {
        Ok(b) => b,
        Err(err) => {
            write_stderr_line(&err);
            return GiftExitCode::Failure.to_exit_code();
        }
    };

    let command_count = match bridge
        .block_on_timeout(std::time::Duration::from_millis(250), async {
            manifest.len()
        }) {
        Ok(n) => n,
        Err(err) => {
            write_stderr_line(&err);
            return GiftExitCode::Failure.to_exit_code();
        }
    };

    let indexed_sizes = match bridge.run_indexed_batch(manifest.clone(), |entry| entry.len()) {
        Ok(sizes) => sizes,
        Err(err) => {
            write_stderr_line(&err);
            return GiftExitCode::Failure.to_exit_code();
        }
    };

    #[cfg(feature = "sota-wheels")]
    let miette_probe = {
        let diag = miette_diag::GiftCliMietteDiagnostic::new(
            ERR_CLI_FAILED,
            "cli-schema diagnostic probe",
            "giftc.schema",
            "giftc --cli-schema\n",
        )
        .with_span(0, 5, "binary")
        .with_help("2-tier clap schema ready");
        let _narratable = miette_diag::render_narratable_report(&diag);
        let _json = miette_diag::render_json_report(&diag);
        let _snippet = miette_diag::render_diagnostic_snippet(
            ERR_CLI_FAILED,
            "cli-schema probe",
            "giftc.schema",
            "giftc --cli-schema\n",
        );
        true
    };
    #[cfg(not(feature = "sota-wheels"))]
    let miette_probe = false;

    let payload = serde_json::json!({
        "binary": schema_name,
        "schema_consistent": schema_consistent,
        "command_count": command_count,
        "indexed_entry_count": indexed_sizes.len(),
        "miette_enabled": miette_probe,
        "validated_path": validated_path.as_ref().ok(),
        "validation_error": validated_path.as_ref().err(),
        "commands": manifest,
    });

    match wrap_json_envelope_ok("cli-schema", payload) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        Err((_, msg)) => {
            write_stderr_line(&msg);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_migrate(args: &[String]) -> ExitCode {
    let path = match args {
        [] => {
            write_stderr_line(
                "Usage: giftc migrate <file.gift>  # Canonical P-1 surface check & single-brace formatting",
            );
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
        [arg] if arg == "-h" || arg == "--help" => {
            return match write_stdout_line(
                "Usage: giftc migrate <file.gift>  # Canonical P-1 surface check & single-brace formatting",
            ) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        [arg] if !arg.starts_with('-') => arg,
        _ => {
            write_stderr_line("error: `giftc migrate` expects exactly one <file.gift> argument");
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };
    match std::fs::read_to_string(path) {
        Ok(src) => {
            let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
            match frontend.parse_p1_cst(&src) {
                Ok(_) => match write_stdout_line(&gift_cli::format_source(&src)) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                },
                Err(errs) => {
                    #[cfg(feature = "sota-wheels")]
                    {
                        let rendered = miette_diag::render_diagnostic_snippet(
                            ERR_MIGRATE_FAILED,
                            &errs.join("; "),
                            path,
                            &src,
                        );
                        write_stderr_line(&rendered);
                    }
                    #[cfg(not(feature = "sota-wheels"))]
                    write_stderr_line(&format!("{ERR_MIGRATE_FAILED}: {}", errs.join("; ")));
                    GiftExitCode::Failure.to_exit_code()
                }
            }
        }
        Err(e) => {
            write_stderr_line(&format!("{ERR_E_IO_READ}: {path}: {e}"));
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

include!("cmd/core_cmds.rs");
include!("cmd/workspace_cmds.rs");
include!("cmd/spine_fuzz_cmds.rs");
include!("cmd/audit_ops_cmds.rs");
include!("cmd/tests/cli_unit_tests.rs");
