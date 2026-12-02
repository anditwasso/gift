// SPDX-License-Identifier: MPL-2.0
//! End-to-end CLI integration tests for `giftc` (`TEST-SEP` compliant).

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const SMOKE_42: &str = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn run_giftc(args: &[&str]) -> Output {
    Command::new(giftc_bin())
        .args(args)
        .output()
        .expect("spawn giftc binary")
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn temp_dir(tag: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("giftc_cli_test_{tag}_{}_{seq}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn debug_dap_self_test_handles_all_core_requests() {
    let out = run_giftc(&["debug", "--dap", "--self-test"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    assert!(stdout_str(&out).contains("5 DAP requests verified"));
}

#[test]
fn parses_help_and_version() {
    for args in [&[][..], &["--help"], &["-h"]] {
        let out = run_giftc(args);
        assert!(out.status.success(), "help failed for {args:?}");
        assert!(stdout_str(&out).contains("giftc"));
    }
    for flag in ["--version", "-V"] {
        let out = run_giftc(&[flag]);
        assert!(out.status.success(), "version failed for {flag}");
        assert!(stdout_str(&out).contains("giftc"));
    }
}

#[test]
fn routes_all_fifteen_subcommands_and_inspect() {
    let subcommands = [
        "build",
        "check",
        "run",
        "verify",
        "doctor",
        "test",
        "fmt",
        "doc",
        "lint",
        "fix",
        "lsp",
        "pkg",
        "compat-check",
        "bindgen",
        "mcp",
        "inspect",
    ];
    for name in subcommands {
        let out = run_giftc(&[name, "--flag"]);
        assert!(
            out.status.success(),
            "`giftc {name} --flag` failed: {}",
            stderr_str(&out)
        );
        let stdout = stdout_str(&out);
        assert!(
            stdout.contains(name) || stdout.contains("OK"),
            "unexpected output for `{name}`: {stdout}"
        );
    }
}

#[test]
fn rejects_unknown_subcommand() {
    let out = run_giftc(&["not-a-command"]);
    assert!(!out.status.success());
    assert!(stderr_str(&out).contains("unknown giftc subcommand"));
}

#[test]
fn build_target_validation_lists_all_supported_targets() {
    let dir = temp_dir("bad_target");
    let src = dir.join("smoke.gift");
    fs::write(&src, SMOKE_42).expect("write smoke.gift");
    let out = run_giftc(&["build", src.to_str().unwrap(), "--target", "mips"]);
    let _ = fs::remove_dir_all(&dir);

    assert!(!out.status.success());
    let err = stderr_str(&out);
    for valid in [
        "elf64",
        "cranelift",
        "pe64",
        "aarch64",
        "aarch64-elf64",
        "riscv64",
        "macho64",
        "wasm",
        "spirv",
    ] {
        assert!(
            err.contains(valid),
            "unknown target error missing `{valid}`: {err}"
        );
    }
}

#[test]
fn run_executes_smoke_program_and_respects_capability_flags() {
    let dir = temp_dir("run_smoke");
    let src = dir.join("smoke.gift");
    fs::write(&src, SMOKE_42).expect("write smoke.gift");

    let out = run_giftc(&["run", src.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    assert!(stdout_str(&out).contains("exit=42"));

    let out_caps = run_giftc(&[
        "run",
        src.to_str().unwrap(),
        "--allow-net",
        "--allow-fs",
        "--allow-clock",
        "--allow-env",
        "--allow-ai",
        "--allow-ffi",
        "--allow-subproc",
    ]);
    assert!(
        out_caps.status.success(),
        "stderr: {}",
        stderr_str(&out_caps)
    );
    assert!(stdout_str(&out_caps).contains("exit=42"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn doctor_verifies_all_nine_subsystems() {
    let out = run_giftc(&["doctor"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let report = stdout_str(&out);
    for name in [
        "gift-ir",
        "gift-syntax",
        "gift-typeck",
        "gift-mem",
        "gift-effect",
        "gift-verify",
        "gift-codegen",
        "gift-runtime",
        "gift-lsp",
    ] {
        assert!(
            report.contains(name),
            "doctor output missing {name}: {report}"
        );
    }
}

#[test]
fn bindgen_parses_languages_and_emits_rust_2024() {
    let dir = temp_dir("bindgen");
    let src = dir.join("interop.gift");
    fs::write(&src, "fn add_one(x: I64) -> I64 {\n  x + 1\n}\n").expect("write interop.gift");
    let src_str = src.to_str().unwrap();

    let ok_rust = run_giftc(&["bindgen", "--lang", "rust", src_str]);
    assert!(ok_rust.status.success(), "stderr: {}", stderr_str(&ok_rust));
    assert!(stdout_str(&ok_rust).contains("add_one"));

    let bad_lang = run_giftc(&["bindgen", "--lang", "cobol", src_str]);
    assert!(!bad_lang.status.success());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn inspect_reports_pipeline_metrics_and_exports_causal_quadruple() {
    let dir = temp_dir("inspect");
    let src = dir.join("inspect_smoke.gift");
    let jsonl = dir.join("smoke.causal.jsonl");
    fs::write(&src, SMOKE_42).expect("write inspect_smoke.gift");

    let out = run_giftc(&["inspect", src.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let report = stdout_str(&out);
    for s in [
        "giftc inspect OK:",
        "UpqNode(s)",
        "gcm_hoisted=",
        "slp_packs=",
        "George-Appel IRC:",
        "Pettis-Hansen Layout:",
        "Compiler-derived ranges (Wall 1):",
        "PersistedCps:",
    ] {
        assert!(report.contains(s), "inspect report missing `{s}`: {report}");
    }

    let exp = run_giftc(&[
        "inspect",
        src.to_str().unwrap(),
        "--export-causal-quadruple",
        jsonl.to_str().unwrap(),
    ]);
    assert!(exp.status.success(), "stderr: {}", stderr_str(&exp));
    assert!(stdout_str(&exp).contains("exported"));
    let jsonl_text = fs::read_to_string(&jsonl).expect("read causal jsonl");
    assert!(jsonl_text.contains("gift.causal_quadruple.v1"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn verify_produces_distinct_certificates_for_distinct_programs() {
    let dir = temp_dir("verify_distinct");
    let src_a = dir.join("alpha.gift");
    let src_b = dir.join("beta.gift");
    let cert_a = dir.join("alpha.gfc3");
    let cert_b = dir.join("beta.gfc3");
    fs::write(&src_a, "fn alpha() -> I64 { 1 }\n").expect("write alpha");
    fs::write(&src_b, "fn beta(x: I64) -> I64 { x + 2 }\n").expect("write beta");

    let va = run_giftc(&[
        "verify",
        src_a.to_str().unwrap(),
        "--emit-gfc3",
        cert_a.to_str().unwrap(),
    ]);
    let vb = run_giftc(&[
        "verify",
        src_b.to_str().unwrap(),
        "--emit-gfc3",
        cert_b.to_str().unwrap(),
    ]);
    assert!(va.status.success(), "alpha verify: {}", stderr_str(&va));
    assert!(vb.status.success(), "beta verify: {}", stderr_str(&vb));

    let bytes_a = fs::read(&cert_a).expect("read alpha.gfc3");
    let bytes_b = fs::read(&cert_b).expect("read beta.gfc3");
    assert_ne!(bytes_a, bytes_b);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn build_targets_emit_pe64_macho64_wasm_gftspan1_and_cranelift_exe() {
    let dir = temp_dir("targets");
    let src = dir.join("smoke.gift");
    let pe_out = dir.join("smoke.exe");
    let macho_out = dir.join("smoke.macho64");
    let wasm_out = dir.join("smoke.wasm");
    let span_out = dir.join("smoke.gftspan1");
    let clif_out = dir.join(format!("smoke.cranelift{}", std::env::consts::EXE_SUFFIX));
    fs::write(&src, SMOKE_42).expect("write smoke.gift");
    let src_str = src.to_str().unwrap();

    let pe = run_giftc(&[
        "build",
        src_str,
        "--target",
        "pe64",
        "-o",
        pe_out.to_str().unwrap(),
    ]);
    assert!(pe.status.success(), "pe64: {}", stderr_str(&pe));
    let pe_bytes = fs::read(&pe_out).expect("read pe64");
    assert!(pe_bytes.len() >= 64 && &pe_bytes[0..2] == b"MZ");

    let macho = run_giftc(&[
        "build",
        src_str,
        "--target",
        "macho64",
        "-o",
        macho_out.to_str().unwrap(),
    ]);
    assert!(macho.status.success(), "macho64: {}", stderr_str(&macho));
    let macho_bytes = fs::read(&macho_out).expect("read macho64");
    assert!(macho_bytes.len() >= 32 && macho_bytes[0..4] == [0xCF, 0xFA, 0xED, 0xFE]);

    let wasm = run_giftc(&[
        "build",
        src_str,
        "--target",
        "wasm",
        "-o",
        wasm_out.to_str().unwrap(),
        "--emit-spans",
        span_out.to_str().unwrap(),
    ]);
    assert!(wasm.status.success(), "wasm: {}", stderr_str(&wasm));
    assert!(stdout_str(&wasm).contains("gftspan1="));
    let span_bytes = fs::read(&span_out).expect("read GFTSPAN1");
    assert!(span_bytes.starts_with(b"GFTSPAN1"));

    let clif = run_giftc(&[
        "build",
        src_str,
        "--target",
        "cranelift-exe",
        "-o",
        clif_out.to_str().unwrap(),
    ]);
    assert!(
        clif.status.success(),
        "cranelift-exe: {}",
        stderr_str(&clif)
    );
    let clif_status = Command::new(&clif_out)
        .status()
        .expect("run the linked host executable");
    assert_eq!(clif_status.code(), Some(42));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn check_and_verify_support_llm_compact() {
    let dir = temp_dir("llm_compact");
    let src = dir.join("smoke.gift");
    fs::write(&src, SMOKE_42).expect("write smoke.gift");
    let src_str = src.to_str().unwrap();

    let check_out = run_giftc(&["check", src_str, "--llm-compact"]);
    assert!(
        check_out.status.success(),
        "check --llm-compact: {}",
        stderr_str(&check_out)
    );
    assert!(stdout_str(&check_out).starts_with("OK|check|"));

    let verify_out = run_giftc(&["verify", src_str, "--llm-compact"]);
    assert!(
        verify_out.status.success(),
        "verify --llm-compact: {}",
        stderr_str(&verify_out)
    );
    assert!(stdout_str(&verify_out).starts_with("OK|verify|"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multifile_stdlib_showcase_runs_via_cli() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf();
    let showcase = workspace_root.join("examples/v1_showcase/05_multifile_stdlib_app.gift");
    if showcase.is_file() {
        let out = run_giftc(&["run", showcase.to_str().unwrap()]);
        assert!(out.status.success(), "stderr: {}", stderr_str(&out));
        let stdout = stdout_str(&out);
        assert!(stdout.contains("giftc run OK:"));
        assert!(!stdout.contains("exit=0,"));
    }
}
