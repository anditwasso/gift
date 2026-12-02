// SPDX-License-Identifier: MPL-2.0
//! Gift compiler, checker, formal verification driver, and developer CLI (`giftc`).
//!
//! Provides single-spine frontend checking, multi-target codegen (`elf64`, `pe64`, `aarch64`,
//! `macho64`, `riscv64`, `wasm`, `spirv`, `rust0`), `GFC3-v1` certificate emission, deterministic
//! `UpqVm` execution, LSP 3.17, MCP 2.0, and DAP (`giftc debug --dap`) stdio servers.

#![forbid(unsafe_code)]

mod build_targets;
mod causal_export;
mod commands;
mod dap;
mod render;

use crate::causal_export::{format_llm_compact_diagnostics, format_llm_compact_single_error};
use gift_effect::check_upq_function_effects;
use gift_ir::hash::Sha256;
use gift_ir::module::UpqModule;
use gift_mem::check_upq_function_mem;
use gift_syntax::lexer::lex;
use gift_syntax::lint::LintEngine;
use gift_syntax::lower::lower_source_file;
use gift_syntax::module_loader::{ModuleLoader, TreeShakeStats};
use gift_syntax::parser::parse;
use gift_typeck::check_upq_module;
use gift_verify::e2e_bridge::verify_module_contracts_and_emit_gfc3;
use gift_verify::gfc3_emit::Gfc3Certificate;
use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::ExitCode;

use crate::build_targets::{run_build, run_eject, run_inspect};
use crate::commands::{
    run_bindgen, run_check_or_verify, run_compat_check, run_debug, run_doc, run_doctor, run_exec,
    run_fmt_or_fix, run_lsp, run_mcp, run_pkg, run_test,
};
use crate::render::{VERSION, escape_terminal_controls, format_diagnostics, render_help};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subcommand {
    Build,
    Check,
    Run,
    Verify,
    Doctor,
    Test,
    Fmt,
    Doc,
    Lint,
    Fix,
    Lsp,
    Debug,
    Pkg,
    CompatCheck,
    Bindgen,
    Eject,
    Mcp,
    Inspect,
}

const SUBCOMMANDS: &[(&str, Subcommand)] = &[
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
    ("debug", Subcommand::Debug),
    ("pkg", Subcommand::Pkg),
    ("compat-check", Subcommand::CompatCheck),
    ("bindgen", Subcommand::Bindgen),
    ("eject", Subcommand::Eject),
    ("mcp", Subcommand::Mcp),
    ("inspect", Subcommand::Inspect),
];

impl Subcommand {
    pub(crate) fn from_str(s: &str) -> Option<Self> {
        SUBCOMMANDS
            .iter()
            .find_map(|&(name, cmd)| (name == s).then_some(cmd))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Run { cmd: Subcommand, rest: Vec<String> },
}

pub(crate) struct FrontendOutput {
    pub(crate) module: UpqModule,
    pub(crate) token_count: usize,
    pub(crate) checked_functions: usize,
    pub(crate) checked_types: usize,
    pub(crate) checked_nodes: usize,
    pub(crate) loaded_modules: usize,
    pub(crate) tree_shake: TreeShakeStats,
}

pub(crate) struct VerifySummary {
    pub(crate) obligations_proved: usize,
    pub(crate) certificate: Gfc3Certificate,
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
        other => {
            let cmd = Subcommand::from_str(other)
                .ok_or_else(|| format!("unknown giftc subcommand: {other}"))?;
            Ok(CliAction::Run {
                cmd,
                rest: iter.collect(),
            })
        }
    }
}

pub(crate) fn has_flag(rest: &[String], flag: &str) -> bool {
    rest.iter().any(|a| a == flag)
}

pub(crate) fn flag_value(rest: &[String], flag: &str) -> Option<String> {
    let prefix = format!("{flag}=");
    for (idx, arg) in rest.iter().enumerate() {
        if let Some(val) = arg.strip_prefix(&prefix) {
            return Some(val.to_owned());
        }
        if arg == flag {
            return rest.get(idx + 1).cloned();
        }
    }
    None
}

pub(crate) fn first_positional<'a>(rest: &'a [String], value_flags: &[&str]) -> Option<&'a str> {
    let mut skip_next = false;
    for arg in rest {
        if skip_next {
            skip_next = false;
            continue;
        }
        if value_flags.contains(&arg.as_str()) {
            skip_next = true;
            continue;
        }
        if !arg.starts_with('-') {
            return Some(arg.as_str());
        }
    }
    None
}

pub(crate) fn read_source(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))
}

pub(crate) fn write_file(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<(), String> {
    let p = path.as_ref();
    fs::write(p, data).map_err(|e| format!("failed to write {}: {e}", p.display()))
}

pub(crate) fn load_and_compile(path: &str) -> Result<(String, FrontendOutput), String> {
    load_and_compile_with_mode(path, false)
}

pub(crate) fn load_and_compile_with_mode(
    path: &str,
    llm_compact: bool,
) -> Result<(String, FrontendOutput), String> {
    let loaded = ModuleLoader::new().load_file(path).map_err(|e| {
        if llm_compact {
            format_llm_compact_single_error(path, "", 0, 0, "E-MOD-LOAD", &e.to_string(), None)
        } else {
            format!("module load failed on {path}: {e}")
        }
    })?;
    let mut front = compile_frontend_with_mode(path, &loaded.merged_source, llm_compact)?;
    front.loaded_modules = loaded.module_order.len();
    front.tree_shake = loaded.tree_shake;
    Ok((loaded.merged_source, front))
}

pub(crate) fn module_name_from_path(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
}

pub(crate) fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

/// Shared v0.3.0 frontend: lex -> parse -> lower -> typeck -> per-function mem + effect checks.
pub(crate) fn compile_frontend(path: &str, src: &str) -> Result<FrontendOutput, String> {
    compile_frontend_with_mode(path, src, false)
}

pub(crate) fn compile_frontend_with_mode(
    path: &str,
    src: &str,
    llm_compact: bool,
) -> Result<FrontendOutput, String> {
    let lex_out = lex(src);
    if let Some(first_err) = lex_out.errors.first() {
        if llm_compact {
            return Err(format_llm_compact_single_error(
                path,
                src,
                usize::try_from(first_err.start).unwrap_or(0),
                usize::try_from(first_err.end).unwrap_or(0),
                "E-LEX-INVALID",
                &first_err.message,
                None,
            ));
        }
        return Err(format!(
            "frontend failed on {path}: {} lex error(s)",
            lex_out.errors.len()
        ));
    }
    let parsed = parse(src);
    if let Some(first_pd) = parsed.diagnostics.first() {
        if llm_compact {
            return Err(format_llm_compact_single_error(
                path,
                src,
                usize::try_from(first_pd.span.start).unwrap_or(0),
                usize::try_from(first_pd.span.end).unwrap_or(0),
                "E-SYN-PARSE",
                &first_pd.message,
                None,
            ));
        }
        return Err(format!(
            "frontend failed on {path}: {} parse error(s)",
            parsed.diagnostics.len()
        ));
    }
    let lowered = lower_source_file(path, &parsed.cst, src);
    if lowered.has_errors() {
        if llm_compact {
            return Err(format_llm_compact_diagnostics(
                path,
                src,
                &lowered.diagnostics,
            ));
        }
        return Err(format!(
            "lowering failed on {path}: {} error(s): {}",
            lowered.diagnostics.len(),
            format_diagnostics(path, src, &lowered.diagnostics)
        ));
    }
    let module = lowered.module;
    let typeck = check_upq_module(&module);
    if !typeck.is_ok() {
        if llm_compact {
            return Err(format_llm_compact_diagnostics(
                path,
                src,
                &typeck.diagnostics,
            ));
        }
        return Err(format!(
            "typeck failed on {path}: {}",
            format_diagnostics(path, src, &typeck.diagnostics)
        ));
    }

    let mut checked_nodes = 0usize;
    for arena in &module.functions {
        let Some(sig) = module.find_sig_by_id(arena.fn_def_id) else {
            return Err(format!(
                "frontend invariant error on {path}: missing signature for fn_def_id {}",
                arena.fn_def_id
            ));
        };
        let mem = check_upq_function_mem(arena, sig, &module.types);
        if !mem.is_ok() {
            if llm_compact {
                return Err(format_llm_compact_diagnostics(path, src, &mem.diagnostics));
            }
            return Err(format!(
                "memory check failed in `{}` ({path}): {}",
                sig.name,
                format_diagnostics(path, src, &mem.diagnostics)
            ));
        }
        checked_nodes = checked_nodes.saturating_add(mem.checked_nodes);
        let eff = check_upq_function_effects(arena, sig, &module.effect_names);
        if !eff.is_ok() {
            if llm_compact {
                return Err(format_llm_compact_diagnostics(path, src, &eff.diagnostics));
            }
            return Err(format!(
                "effect check failed in `{}` ({path}): {}",
                sig.name,
                format_diagnostics(path, src, &eff.diagnostics)
            ));
        }
    }

    Ok(FrontendOutput {
        module,
        token_count: lex_out.tokens.len(),
        checked_functions: typeck.checked_functions,
        checked_types: typeck.checked_types,
        checked_nodes,
        loaded_modules: 1,
        tree_shake: TreeShakeStats {
            total_fns: typeck.checked_functions,
            kept_fns: typeck.checked_functions,
            pruned_fns: 0,
        },
    })
}

pub(crate) fn verify_module(
    module: &UpqModule,
    src_bytes: &[u8],
    emit_gfc3_path: Option<&str>,
) -> Result<VerifySummary, String> {
    let artifact_sha256 = sha256_bytes(src_bytes);
    let (obligations_proved, bytes) =
        verify_module_contracts_and_emit_gfc3(module, artifact_sha256)?;
    if bytes.len() < 48 {
        return Err(format!(
            "gfc3 emit error: invalid certificate length {} (< 48 bytes)",
            bytes.len()
        ));
    }
    let flags = u16::from_le_bytes([bytes[10], bytes[11]]);
    let payload_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let mut target_sha256 = [0u8; 32];
    target_sha256.copy_from_slice(&bytes[16..48]);
    let vc_sha256 = sha256_bytes(&bytes[48..]);
    let certificate = Gfc3Certificate {
        bytes,
        vc_sha256,
        target_sha256,
        payload_len,
        flags,
        term_count: u32::try_from(module.functions.len().max(1)).unwrap_or(u32::MAX),
        input_clause_count: u32::try_from(obligations_proved.max(1)).unwrap_or(u32::MAX),
        step_count: 1,
    };
    if let Some(out_path) = emit_gfc3_path {
        fs::write(out_path, &certificate.bytes)
            .map_err(|e| format!("failed to write GFC3 certificate {out_path}: {e}"))?;
    }
    Ok(VerifySummary {
        obligations_proved,
        certificate,
    })
}

fn dispatch(action: CliAction) -> Result<String, String> {
    match action {
        CliAction::Help => Ok(render_help()),
        CliAction::Version => Ok(format!("giftc {VERSION}")),
        CliAction::Run { cmd, rest } => match cmd {
            Subcommand::Build => run_build(&rest),
            Subcommand::Check => run_check_or_verify(&rest, false),
            Subcommand::Run => run_exec(&rest),
            Subcommand::Verify => run_check_or_verify(&rest, true),
            Subcommand::Doctor => run_doctor(),
            Subcommand::Test => run_test(),
            Subcommand::Fmt => run_fmt_or_fix(&rest, false),
            Subcommand::Doc => run_doc(&rest),
            Subcommand::Lint => match first_positional(&rest, &[]) {
                Some(p) => Ok(format!(
                    "giftc lint OK: {p} ({} finding(s))",
                    LintEngine::default().check(p, &read_source(p)?).len()
                )),
                None => Ok("giftc lint: pass <file.gift>".into()),
            },
            Subcommand::Fix => run_fmt_or_fix(&rest, true),
            Subcommand::Lsp => run_lsp(&rest),
            Subcommand::Debug => run_debug(&rest),
            Subcommand::Pkg => run_pkg(&rest),
            Subcommand::CompatCheck => run_compat_check(&rest),
            Subcommand::Bindgen => run_bindgen(&rest),
            Subcommand::Eject => run_eject(&rest),
            Subcommand::Mcp => run_mcp(&rest),
            Subcommand::Inspect => run_inspect(&rest),
        },
    }
}

fn print_cli_output(text: &str) {
    if io::stdout().is_terminal() {
        println!("{}", escape_terminal_controls(text));
    } else {
        println!("{text}");
    }
}

pub(crate) fn main() -> ExitCode {
    match parse_args(env::args().skip(1)).and_then(dispatch) {
        Ok(out) => {
            if !out.is_empty() {
                print_cli_output(&out);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            if err.starts_with("E|") {
                println!("{}", escape_terminal_controls(&err));
            } else {
                let mut lines = err.lines();
                eprintln!(
                    "error: {}",
                    escape_terminal_controls(lines.next().unwrap_or_default())
                );
                for line in lines {
                    eprintln!("  {}", escape_terminal_controls(line));
                }
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "cli_p1_tests.rs"]
mod cli_p1_tests;
#[cfg(test)]
#[path = "cli_p2_tests.rs"]
mod cli_p2_tests;
#[cfg(test)]
#[path = "cli_p3_tests.rs"]
mod cli_p3_tests;
