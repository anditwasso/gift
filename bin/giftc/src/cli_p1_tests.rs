// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `giftc` CLI argument parsing, routing, and target parsing.

use super::{CliAction, Subcommand, compile_frontend, dispatch, parse_args, run_doctor};
use crate::build_targets::{BuildTarget, parse_build_target};
use crate::commands::{build_capability_gate, parse_bindgen_lang};
use gift_codegen::rust_bindgen::emit_rust_2024_interop;
use gift_runtime::UpqVm;

const SMOKE_42: &str = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|&s| s.to_owned()).collect()
}

#[test]
fn debug_dap_self_test_handles_all_core_requests() {
    let parsed = parse_args(["debug", "--dap", "--self-test"]).expect("parse debug");
    assert_eq!(
        parsed,
        CliAction::Run {
            cmd: Subcommand::Debug,
            rest: args(&["--dap", "--self-test"]),
        }
    );
    let out = dispatch(parsed).expect("dap self-test succeeds");
    assert!(out.contains("5 DAP requests verified"));
}

#[test]
fn parses_help_and_version() {
    assert_eq!(parse_args(Vec::<String>::new()), Ok(CliAction::Help));
    for f in ["--help", "-h"] {
        assert_eq!(parse_args([f]), Ok(CliAction::Help));
    }
    for f in ["--version", "-V"] {
        assert_eq!(parse_args([f]), Ok(CliAction::Version));
    }
}

#[test]
fn routes_all_fifteen_subcommands() {
    let cases = [
        ("build", Subcommand::Build),
        ("check", Subcommand::Check),
        ("run", Subcommand::Run),
        ("verify", Subcommand::Verify),
        ("doctor", Subcommand::Doctor),
        ("test", Subcommand::Test),
        ("fmt", Subcommand::Fmt),
        ("doc", Subcommand::Doc),
        ("lint", Subcommand::Lint),
        ("fix", Subcommand::Fix),
        ("lsp", Subcommand::Lsp),
        ("pkg", Subcommand::Pkg),
        ("compat-check", Subcommand::CompatCheck),
        ("bindgen", Subcommand::Bindgen),
        ("mcp", Subcommand::Mcp),
    ];
    assert_eq!(cases.len(), 15);
    for (name, expected) in cases {
        let parsed = parse_args([name, "--flag"]).expect("valid subcommand");
        assert_eq!(
            parsed,
            CliAction::Run {
                cmd: expected,
                rest: args(&["--flag"])
            }
        );
        let out = dispatch(parsed).expect("dispatch succeeds");
        assert!(out.contains(name) || out.contains("OK"));
    }
}

#[test]
fn rejects_unknown_subcommand() {
    assert!(
        parse_args(["not-a-command"])
            .expect_err("should fail")
            .contains("unknown giftc subcommand")
    );
}

#[test]
fn build_target_parsing_supports_elf64_pe64_wasm() {
    assert_eq!(parse_build_target(&[]), Ok(BuildTarget::Elf64));
    assert_eq!(
        parse_build_target(&args(&["--wasm"])),
        Ok(BuildTarget::Wasm)
    );
    assert_eq!(
        parse_build_target(&args(&["--target", "pe64"])),
        Ok(BuildTarget::Pe64)
    );
    assert_eq!(
        parse_build_target(&args(&["--target=elf64"])),
        Ok(BuildTarget::Elf64)
    );
    assert_eq!(
        parse_build_target(&args(&["--target", "aarch64"])),
        Ok(BuildTarget::Aarch64Elf64)
    );
    let err = parse_build_target(&args(&["--target", "mips"])).expect_err("mips invalid");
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
fn capability_gate_parses_allow_flags() {
    let closed = build_capability_gate(&[]);
    assert!(closed.check_module_access("std.core").is_ok());
    for m in ["std.net", "std.ai"] {
        assert!(closed.check_module_access(m).is_err());
    }
    let open = build_capability_gate(&args(&[
        "--allow-net",
        "--allow-fs",
        "--allow-clock",
        "--allow-env",
        "--allow-ai",
        "--allow-ffi",
        "--allow-subproc",
    ]));
    for m in ["std.net", "std.fs", "std.time", "std.env", "std.ai"] {
        assert!(open.check_module_access(m).is_ok());
    }
    for m in ["std.mmio", "std.process"] {
        assert!(closed.check_module_access(m).is_err());
        assert!(open.check_module_access(m).is_ok());
    }
}

#[test]
fn frontend_and_vm_execute_smoke_program() {
    let front = compile_frontend("smoke.gift", SMOKE_42).expect("frontend succeeds");
    assert_eq!(
        UpqVm::new()
            .run_module(&front.module)
            .expect("vm succeeds")
            .exit_value,
        42
    );
}

#[test]
fn doctor_verifies_all_nine_subsystems() {
    let report = run_doctor().expect("doctor succeeds");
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
fn bindgen_lang_parsing_and_rust_2024_emit() {
    assert_eq!(parse_bindgen_lang(&[]), Ok("rust"));
    assert_eq!(parse_bindgen_lang(&args(&["--lang", "rust"])), Ok("rust"));
    assert_eq!(parse_bindgen_lang(&args(&["--lang=rust"])), Ok("rust"));
    assert!(parse_bindgen_lang(&args(&["--lang", "cobol"])).is_err());
    let front = compile_frontend("interop.gift", "fn add_one(x: I64) -> I64 {\n  x + 1\n}\n")
        .expect("frontend succeeds");
    assert!(emit_rust_2024_interop(&front.module).contains("add_one"));
}
