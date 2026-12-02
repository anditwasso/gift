// SPDX-License-Identifier: MPL-2.0
//! Subcommand handlers (`check`/`verify`, `run`, `doc`, `bindgen`, `lsp`/`mcp`/`debug`,
//! `doctor`, `fmt`/`fix`, `pkg`, `compat-check`, `test`) for `giftc`.

#![forbid(unsafe_code)]

use crate::causal_export::{format_llm_compact_ok, format_llm_compact_single_error};
use gift_codegen::elf64::compile_upq_to_linux_elf64;
use gift_codegen::pe64::compile_upq_to_windows_pe64;
use gift_codegen::polyglot_bindgen::{emit_python_typing, emit_typescript_dts, emit_wit_interface};
use gift_codegen::rust_bindgen::emit_rust_2024_interop;
use gift_codegen::wasm_emit::compile_module_wasm32;
use gift_ir::upq::UpqNode;
use gift_lsp::{McpTool, WorkspaceIndex, handle_mcp_request, serve_lsp, serve_mcp};
use gift_runtime::{CapFlag, CapabilityGate, STD_MODULES, SimRuntime, UpqVm};
use gift_syntax::doc::extract_docs;
use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::lint::LintEngine;
use std::fs;
use std::io;
use std::mem::size_of;
use std::path::Path;

use crate::render::{VERSION, format_link_summary};
use crate::{
    compile_frontend, first_positional, flag_value, has_flag, load_and_compile,
    load_and_compile_with_mode, module_name_from_path, read_source, sha256_bytes, verify_module,
    write_file,
};

const CAP_FLAGS: &[(&str, CapFlag)] = &[
    ("--allow-net", CapFlag::AllowNet),
    ("--allow-fs", CapFlag::AllowFs),
    ("--allow-clock", CapFlag::AllowClock),
    ("--allow-env", CapFlag::AllowEnv),
    ("--allow-ai", CapFlag::AllowAi),
    ("--allow-ffi", CapFlag::AllowFfi),
    ("--allow-subproc", CapFlag::AllowSubproc),
];

pub(crate) fn build_capability_gate(rest: &[String]) -> CapabilityGate {
    let mut gate = CapabilityGate::deny_all();
    for arg in rest {
        if let Some(&(_, flag)) = CAP_FLAGS.iter().find(|&&(k, _)| k == arg) {
            gate.grant(flag);
        }
    }
    gate
}

pub(crate) fn parse_bindgen_lang(rest: &[String]) -> Result<&'static str, String> {
    match flag_value(rest, "--lang").as_deref() {
        None | Some("rust") => Ok("rust"),
        Some("ts" | "typescript") => Ok("ts"),
        Some("py" | "python") => Ok("python"),
        Some("wit") => Ok("wit"),
        Some(other) => Err(format!(
            "unsupported bindgen target language `{other}` (expected rust, ts, python, or wit)"
        )),
    }
}

pub(crate) fn run_check_or_verify(rest: &[String], force_verify: bool) -> Result<String, String> {
    let llm_compact = has_flag(rest, "--llm-compact");
    let Some(path) = first_positional(rest, &["--emit-gfc3"]) else {
        return Ok(if force_verify {
            "giftc: routed subcommand `verify` (pass <file.gift> [--emit-gfc3 <out.gfc3>] [--llm-compact])"
        } else {
            "giftc: routed subcommand `check` (pass <file.gift> [--verify] [--emit-gfc3 <out.gfc3>] [--llm-compact])"
        }.into());
    };
    let (src, front) = load_and_compile_with_mode(path, llm_compact)?;
    let raw_artifact_bytes = fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let link = format_link_summary(&front);
    let emit_gfc3 = flag_value(rest, "--emit-gfc3");
    if force_verify || has_flag(rest, "--verify") || emit_gfc3.is_some() {
        let summary = verify_module(&front.module, &raw_artifact_bytes, emit_gfc3.as_deref())
            .map_err(|e| {
                if llm_compact {
                    format_llm_compact_single_error(path, &src, 0, 0, "E-VER-CONTRACT", &e, None)
                } else {
                    e
                }
            })?;
        if llm_compact {
            let cmd_label = if force_verify { "verify" } else { "check" };
            return Ok(format_llm_compact_ok(
                cmd_label,
                path,
                front.checked_functions,
                front.checked_types,
                front.checked_nodes,
                0,
            ));
        }
        let n = summary.certificate.bytes.len();
        if force_verify {
            let gfc3_note = emit_gfc3.as_deref().map_or_else(
                || format!(", GFC3 certificate {n} bytes"),
                |o| format!(", emitted {o} ({n} bytes)"),
            );
            return Ok(format!(
                "giftc verify OK: {path} ({} fn(s), {} obligation(s) proved{link}{gfc3_note})",
                front.checked_functions, summary.obligations_proved
            ));
        }
        let gfc3_note = emit_gfc3.as_deref().map_or_else(
            || format!(", GFC3 ({n} bytes)"),
            |o| format!(", GFC3 -> {o} ({n} bytes)"),
        );
        return Ok(format!(
            "giftc check+verify OK: {path} ({} tokens, {} fn(s), {} type(s), {} node(s), {} obligation(s) proved{link}{gfc3_note})",
            front.token_count,
            front.checked_functions,
            front.checked_types,
            front.checked_nodes,
            summary.obligations_proved
        ));
    }
    if llm_compact {
        return Ok(format_llm_compact_ok(
            "check",
            path,
            front.checked_functions,
            front.checked_types,
            front.checked_nodes,
            0,
        ));
    }
    Ok(format!(
        "giftc check OK: {path} ({} tokens, {} fn(s), {} type(s), {} node(s), 0 errors{link})",
        front.token_count, front.checked_functions, front.checked_types, front.checked_nodes
    ))
}

pub(crate) fn run_exec(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc: routed subcommand `run` (pass <file.gift> [--allow-net] [--allow-fs] [--allow-clock] [--allow-env] [--allow-ai])".into());
    };
    let (_, front) = load_and_compile(path)?;
    let res = UpqVm::new()
        .with_gate(build_capability_gate(rest))
        .run_module(&front.module)
        .map_err(|e| format!("runtime error on {path}: {e}"))?;
    let link = format_link_summary(&front);
    let summary = format!(
        "giftc run OK: {path} (exit={}, steps={}{link})",
        res.exit_value, res.steps
    );
    if res.stdout.is_empty() {
        Ok(summary)
    } else {
        Ok(format!("{}\n{summary}", res.stdout.trim_end_matches('\n')))
    }
}

pub(crate) fn run_doc(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc: routed subcommand `doc` (pass <file.gift>)".into());
    };
    let doc = extract_docs(module_name_from_path(path), &read_source(path)?);
    Ok(format!(
        "giftc doc OK: {path} ({} module doc(s), {} item doc(s), {} doctest(s))\n{}",
        doc.module_docs.len(),
        doc.item_docs.len(),
        doc.doctests.len(),
        doc.render_markdown()
    ))
}

pub(crate) fn run_bindgen(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["--lang", "-o"]) else {
        return Ok("giftc: routed subcommand `bindgen` (pass [--lang rust|ts|python|wit] <file.gift> [-o <out>])".into());
    };
    let lang = parse_bindgen_lang(rest)?;
    let (_, front) = load_and_compile(input)?;
    let generated = match lang {
        "ts" => emit_typescript_dts(&front.module),
        "python" => emit_python_typing(&front.module),
        "wit" => emit_wit_interface(&front.module),
        _ => emit_rust_2024_interop(&front.module),
    };
    if let Some(out_path) = flag_value(rest, "-o") {
        write_file(&out_path, &generated)?;
        Ok(format!(
            "giftc bindgen OK ({lang}): {input} -> {out_path} ({} bytes)",
            generated.len()
        ))
    } else {
        Ok(generated.trim_end_matches('\n').to_owned())
    }
}

fn run_stdio_server(
    name: &str,
    serve: impl FnOnce(io::StdinLock<'_>, io::StdoutLock<'_>, &mut WorkspaceIndex) -> i32,
) -> Result<String, String> {
    let mut idx = WorkspaceIndex::new();
    let code = serve(io::stdin().lock(), io::stdout().lock(), &mut idx);
    if code == 0 {
        Ok(String::new())
    } else {
        Err(format!("giftc {name} exited with status {code}"))
    }
}

pub(crate) fn run_lsp(rest: &[String]) -> Result<String, String> {
    if rest.is_empty() || has_flag(rest, "--stdio") {
        run_stdio_server("lsp", |r, w, i| serve_lsp(r, w, i))
    } else {
        Ok("giftc: routed subcommand `lsp` (pass --stdio or no args to start LSP 3.17 stdio server)".into())
    }
}

pub(crate) fn run_debug(rest: &[String]) -> Result<String, String> {
    let program = flag_value(rest, "--program");
    if has_flag(rest, "--self-test") {
        return crate::dap::run_dap_self_test(program.as_deref());
    }
    if has_flag(rest, "--dap") {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut r = stdin.lock();
        let mut w = stdout.lock();
        let _ = crate::dap::run_dap_server(&mut r, &mut w, program.as_deref())?;
        return Ok(String::new());
    }
    Ok("giftc: routed subcommand `debug` (pass --dap [--program <path>] or --self-test)".into())
}

pub(crate) fn run_mcp(rest: &[String]) -> Result<String, String> {
    if has_flag(rest, "--stdio") {
        return run_stdio_server("mcp", |r, w, i| serve_mcp(r, w, i));
    }
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc: routed subcommand `mcp` (pass --stdio or <file.gift> [symbol])".into());
    };
    let mut idx = WorkspaceIndex::new();
    idx.update_document(path, read_source(path)?);
    let (tool, target) = if rest.len() >= 2 {
        (
            McpTool::HoverSymbol,
            rest.get(1).map_or(path, String::as_str),
        )
    } else {
        (McpTool::CheckDocument, path)
    };
    Ok(handle_mcp_request(&idx, tool, target))
}

pub(crate) fn run_doctor() -> Result<String, String> {
    const SMOKE_SRC: &str = "/// Doctor smoke entry.\nfn main() -> I64 {\n  0\n}\n";
    let node_size = size_of::<UpqNode>();
    if node_size != 16 {
        return Err(format!(
            "gift-ir invariant failed: UpqNode size is {node_size}B (expected 16B)"
        ));
    }
    let front = compile_frontend("doctor_smoke.gift", SMOKE_SRC)?;
    let doc = extract_docs("doctor_smoke", SMOKE_SRC);
    let verify = verify_module(&front.module, SMOKE_SRC.as_bytes(), None)?;
    let elf_bytes = compile_upq_to_linux_elf64(&front.module)?;
    let pe_bytes = compile_upq_to_windows_pe64(&front.module)?;
    let wasm_bytes = compile_module_wasm32(&front.module).map_err(|e| e.to_string())?;
    let vm_res = UpqVm::new()
        .run_module(&front.module)
        .map_err(|e| format!("gift-runtime doctor failed: {e}"))?;
    if vm_res.exit_value != 0 {
        return Err(format!(
            "gift-runtime doctor unexpected exit value: {}",
            vm_res.exit_value
        ));
    }
    let mut idx = WorkspaceIndex::new();
    idx.update_document("doctor_smoke.gift", SMOKE_SRC.to_owned());
    let mcp_out = handle_mcp_request(&idx, McpTool::CheckDocument, "doctor_smoke.gift");

    Ok(format!(
        "giftc doctor OK (v{VERSION}, 9/9 subsystems healthy):\n\
         - gift-ir: OK (UpqNode={node_size}B)\n\
         - gift-syntax: OK ({} tokens, {} item doc(s))\n\
         - gift-typeck: OK ({} fn(s), {} type(s))\n\
         - gift-mem: OK ({} node(s) checked)\n\
         - gift-effect: OK (0 violations)\n\
         - gift-verify: OK ({} obligation(s), GFC3={}B)\n\
         - gift-codegen: OK (ELF64={}B, PE64={}B, Wasm-Det={}B)\n\
         - gift-runtime: OK (UpqVm exit={}, std modules={})\n\
         - gift-lsp: OK (MCP response={}B)",
        front.token_count,
        doc.item_docs.len(),
        front.checked_functions,
        front.checked_types,
        front.checked_nodes,
        verify.obligations_proved,
        verify.certificate.bytes.len(),
        elf_bytes.len(),
        pe_bytes.len(),
        wasm_bytes.len(),
        vm_res.exit_value,
        STD_MODULES.len(),
        mcp_out.len()
    ))
}

pub(crate) fn run_fmt_or_fix(rest: &[String], is_fix: bool) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok(if is_fix {
            "giftc fix: pass <file.gift> [--write]"
        } else {
            "giftc fmt: pass <file.gift> [--write] [--check]"
        }
        .into());
    };
    let src = read_source(path)?;
    let err_tag = if is_fix {
        "fix format error"
    } else {
        "fmt error"
    };
    let formatted =
        format_source(&src, &FormatConfig::default()).map_err(|e| format!("{err_tag}: {e}"))?;
    let write_in_place = rest.iter().any(|a| ["--write", "-w"].contains(&a.as_str()));
    if !is_fix && has_flag(rest, "--check") && formatted != src {
        return Err(format!(
            "giftc fmt --check FAILED: {path} is not canonically formatted"
        ));
    }
    if write_in_place && formatted != src {
        write_file(path, &formatted)?;
    }
    if is_fix {
        let engine = LintEngine::default();
        let (before, after) = (
            engine.check(path, &src).len(),
            engine.check(path, &formatted).len(),
        );
        let mode = if write_in_place {
            ", applied"
        } else {
            ", dry-run"
        };
        Ok(format!(
            "giftc fix OK: {path} (findings {before} -> {after}, {} bytes{mode})",
            formatted.len()
        ))
    } else {
        if !write_in_place && !has_flag(rest, "--check") {
            return Ok(formatted.trim_end_matches('\n').to_owned());
        }
        let mode = if write_in_place {
            ", written"
        } else {
            ", clean"
        };
        Ok(format!(
            "giftc fmt OK: {path} ({} bytes formatted{mode})",
            formatted.len()
        ))
    }
}

pub(crate) fn run_pkg(rest: &[String]) -> Result<String, String> {
    let sub = rest.first().map_or("check", String::as_str);
    let dir = rest.get(1).map_or(".", String::as_str);
    let root = Path::new(dir);
    let (manifest_path, lock_path) = (root.join("gift.toml"), root.join("gift.lock"));
    match sub {
        "init" => {
            if !manifest_path.exists() {
                let name = root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("gift_pkg");
                write_file(
                    &manifest_path,
                    format!(
                        "[package]\nname = \"{name}\"\nversion = \"0.2.0\"\nedition = \"2026\"\n"
                    ),
                )?;
            }
            Ok(format!("giftc pkg init OK: {}", manifest_path.display()))
        }
        "lock" => {
            let manifest = fs::read(&manifest_path)
                .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
            let hex: String = sha256_bytes(&manifest)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            write_file(
                &lock_path,
                format!("# Gift deterministic lockfile (v0.2.0)\nmanifest_sha256 = \"{hex}\"\n"),
            )?;
            Ok(format!(
                "giftc pkg lock OK: {} (sha256={hex})",
                lock_path.display()
            ))
        }
        _ => Ok(format!(
            "giftc pkg check OK: dir={dir} (gift.toml={}, gift.lock={})",
            manifest_path.exists(),
            lock_path.exists()
        )),
    }
}

pub(crate) fn run_compat_check(rest: &[String]) -> Result<String, String> {
    let pos: Vec<&str> = rest
        .iter()
        .filter(|a| !a.starts_with('-'))
        .map(String::as_str)
        .collect();
    if pos.len() < 2 {
        return Ok("giftc compat-check: pass <baseline.gift> <candidate.gift>".into());
    }
    let (_, base) = load_and_compile(pos[0])?;
    let (_, cand) = load_and_compile(pos[1])?;
    let mut breaking = Vec::new();
    for sig in &base.module.fn_sigs {
        match cand.module.fn_sigs.iter().find(|c| c.name == sig.name) {
            None => breaking.push(format!("removed public symbol `{}`", sig.name)),
            Some(c) => {
                if c.param_count != sig.param_count {
                    breaking.push(format!(
                        "arity changed for `{}` ({} -> {})",
                        sig.name, sig.param_count, c.param_count
                    ));
                }
                if c.ret_type != sig.ret_type {
                    breaking.push(format!("return type changed for `{}`", sig.name));
                }
            }
        }
    }
    if breaking.is_empty() {
        Ok(format!(
            "giftc compat-check OK: {} -> {} ({} signature(s) compatible, 0 breaking changes)",
            pos[0],
            pos[1],
            base.module.fn_sigs.len()
        ))
    } else {
        Err(format!(
            "giftc compat-check FAILED: {} breaking change(s): {}",
            breaking.len(),
            breaking.join("; ")
        ))
    }
}

pub(crate) fn run_test() -> Result<String, String> {
    let (mut s1, mut s2) = (SimRuntime::new(2026), SimRuntime::new(2026));
    for sim in [&mut s1, &mut s2] {
        sim.schedule(10, "smoke", 1);
        sim.drain_all();
    }
    let trace = s1.export_gftrec01();
    s2.verify_replay_parity(&trace).map_err(|e| e.to_string())?;
    Ok(format!(
        "giftc test OK: Tier-2 DST GFTREC01 replay parity verified ({} bytes)",
        trace.len()
    ))
}
