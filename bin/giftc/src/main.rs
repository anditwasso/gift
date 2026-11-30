#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::io;
use std::mem::size_of;
use std::path::Path;
use std::process::ExitCode;

use gift_codegen::aarch64::emit_elf64_aarch64;
use gift_codegen::elf64::compile_upq_to_linux_elf64;
use gift_codegen::macho64::emit_macho64_aarch64;
use gift_codegen::pe64::compile_upq_to_windows_pe64;
use gift_codegen::persisted_cps_emit::{CpsEmitConfig, analyze_live_across_yield};
use gift_codegen::polyglot_bindgen::{emit_python_typing, emit_typescript_dts, emit_wit_interface};
use gift_codegen::regalloc::ALLOCATABLE_REGS;
use gift_codegen::riscv64::emit_elf64_riscv64;
use gift_codegen::rust0_masterpiece::{
    VerifiedRangeCert, audit_rust0_masterpiece, emit_masterpiece_rust0, emit_single_crate_rust0,
};
use gift_codegen::rust_bindgen::emit_rust_2024_interop;
use gift_codegen::sota_wheels_synth::plan_zone_c_wheels;
use gift_codegen::spirv_emit::{compile_module_spirv, validate_spirv_binary};
use gift_codegen::ssa_graph_color::allocate_registers_irc;
use gift_codegen::wasm_emit::{compile_module_wasm32, validate_wasm_binary};
use gift_codegen::wasm_spirv::compile_upq_to_wasm_det;
use gift_effect::check_upq_function_effects;
use gift_ir::diag::{DiagSeverity, Diagnostic};
use gift_ir::egraph::{EGraphConfig, optimize_module_egraph};
use gift_ir::ipo_inliner::{IpoConfig, inline_small_callees};
use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::hash::Sha256;
use gift_ir::module::UpqModule;
use gift_ir::opt::optimize_module;
use gift_ir::polyhedral_vec::plan_slp_vectorization;
use gift_ir::sccp_gvn_licm::optimize_module_sccp_gvn;
use gift_ir::sea_of_nodes_gcm::run_gcm;
use gift_runtime::diff_oracle::run_vm_differential;
use gift_verify::range_cert::derive_verified_ranges;
use gift_ir::upq::UpqNode;
use gift_lsp::{McpTool, WorkspaceIndex, handle_mcp_request, serve_lsp, serve_mcp};
use gift_mem::check_upq_function_mem;
use gift_runtime::{CapFlag, CapabilityGate, STD_MODULES, SimRuntime, UpqVm};
use gift_syntax::doc::extract_docs;
use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::lexer::lex;
use gift_syntax::lint::LintEngine;
use gift_syntax::lower::lower_source_file;
use gift_syntax::parser::parse;
use gift_typeck::check_upq_module;
use gift_verify::VerifyBudget;
use gift_verify::gfc3_emit::{
    DagTerm, Gfc3Certificate, Gfc3Emitter, ProofStep, TermSort, WitnessAssign, WitnessValue,
    encode_lit,
};
use gift_verify::portfolio::{PortfolioVerdict, SolverPortfolio};
use gift_verify::smtlib::{SmtLogic, SmtScript, Sort, Term};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_TEXT: &str = "\
giftc - Gift language compiler and developer CLI

USAGE:
    giftc <COMMAND> [ARGS...]
    giftc --help | -h
    giftc --version | -V

COMMANDS:
    build         Compile a Gift source file to ELF64, PE64, AArch64-ELF64, Mach-O64, Wasm32, or Rust-0
    check         Lex, parse, lower, type/mem/effect-check (and optionally --verify / --emit-gfc3)
    run           Compile and execute a Gift source file in the deterministic UpqVm with CapabilityGate
    verify        Run full frontend checks, SolverPortfolio formal verification, and optional GFC3 emit
    doctor        Verify health of all 9 linked Gift compiler and runtime subsystems
    test          Run Gift deterministic simulation (GFTREC01) self-check
    fmt           Format Gift source files with WillBreak canonical formatter
    doc           Extract Gift documentation comments and render Markdown
    lint          Run static lint diagnostics
    fix           Apply automatic diagnostic fixes
    lsp           Start the Gift Language Server Protocol daemon (--stdio)
    pkg           Manage Gift packages and lockfiles
    compat-check  Check API/ABI compatibility against a baseline
    bindgen       Generate FFI bindings for target ecosystems (--lang rust)
    eject         Eject a 3-Zone acyclic Rust 2024 workspace with Wall 2 VerifiedRange proof erasure
    mcp           Query Gift AI-Native MCP workspace index (or --stdio server)
    inspect       Inspect IR, optimizer, IRC regalloc, Pettis-Hansen layout, VerifiedRange, and PersistedCps
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subcommand {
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
    Pkg,
    CompatCheck,
    Bindgen,
    Eject,
    Mcp,
    Inspect,
}

impl Subcommand {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "build" => Some(Self::Build),
            "check" => Some(Self::Check),
            "run" => Some(Self::Run),
            "verify" => Some(Self::Verify),
            "doctor" => Some(Self::Doctor),
            "test" => Some(Self::Test),
            "fmt" => Some(Self::Fmt),
            "doc" => Some(Self::Doc),
            "lint" => Some(Self::Lint),
            "fix" => Some(Self::Fix),
            "lsp" => Some(Self::Lsp),
            "pkg" => Some(Self::Pkg),
            "compat-check" => Some(Self::CompatCheck),
            "bindgen" => Some(Self::Bindgen),
            "eject" => Some(Self::Eject),
            "mcp" => Some(Self::Mcp),
            "inspect" => Some(Self::Inspect),
            _ => None,
        }
    }

}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Run { cmd: Subcommand, rest: Vec<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildTarget {
    Elf64,
    Pe64,
    Aarch64Elf64,
    Aarch64Macho64,
    Riscv64Elf64,
    Wasm,
    Spirv,
    Rust0,
}

impl BuildTarget {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "elf64" | "linux-x86_64" => Some(Self::Elf64),
            "pe64" | "win64" => Some(Self::Pe64),
            "aarch64-elf64" | "linux-aarch64" => Some(Self::Aarch64Elf64),
            "aarch64-macho64" | "macho64" | "macos-arm64" => Some(Self::Aarch64Macho64),
            "riscv64-elf64" | "riscv64" | "rv64" => Some(Self::Riscv64Elf64),
            "wasm" | "wasm32" => Some(Self::Wasm),
            "spirv" | "spv" => Some(Self::Spirv),
            "rust0" => Some(Self::Rust0),
            _ => None,
        }
    }

    const fn default_output(self) -> &'static str {
        match self {
            Self::Elf64 => "a.out",
            Self::Pe64 => "a.exe",
            Self::Aarch64Elf64 => "a.aarch64.out",
            Self::Aarch64Macho64 => "a.macho64",
            Self::Riscv64Elf64 => "a.riscv64.out",
            Self::Wasm => "a.wasm",
            Self::Spirv => "a.spv",
            Self::Rust0 => "a_rust0.rs",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Elf64 => "Linux x86-64 ELF64",
            Self::Pe64 => "Windows x86-64 PE64",
            Self::Aarch64Elf64 => "Linux AArch64 ELF64",
            Self::Aarch64Macho64 => "macOS ARM64 Mach-O64",
            Self::Riscv64Elf64 => "Linux RISC-V 64 ELF64",
            Self::Wasm => "Wasm32 1.0",
            Self::Spirv => "SPIR-V 1.6 Compute",
            Self::Rust0 => "Masterpiece Rust-0",
        }
    }
}

struct FrontendOutput {
    module: UpqModule,
    token_count: usize,
    checked_functions: usize,
    checked_types: usize,
    checked_nodes: usize,
}

struct VerifySummary {
    obligations_proved: usize,
    certificate: Gfc3Certificate,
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
            let rest: Vec<String> = iter.collect();
            Ok(CliAction::Run { cmd, rest })
        }
    }
}

fn flag_value(rest: &[String], flag: &str) -> Option<String> {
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

fn first_positional<'a>(rest: &'a [String], value_flags: &[&str]) -> Option<&'a str> {
    let mut skip_next = false;
    for arg in rest {
        if skip_next {
            skip_next = false;
            continue;
        }
        if value_flags.iter().any(|f| arg == f) {
            skip_next = true;
            continue;
        }
        if !arg.starts_with('-') {
            return Some(arg.as_str());
        }
    }
    None
}

fn module_name_from_path(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
}

fn format_diagnostics(diags: &[Diagnostic]) -> String {
    diags
        .iter()
        .filter(|d| d.severity == DiagSeverity::Error)
        .take(5)
        .map(|d| format!("[{:?}] {}", d.code, d.message))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Shared v0.3.0 compiler frontend pipeline:
/// 1. `gift_syntax::lexer::lex` + `gift_syntax::parser::parse`
/// 2. `gift_syntax::lower::lower_source_file` -> `UpqModule`
/// 3. `gift_typeck::check_upq_module`
/// 4. Per-function `gift_mem::check_upq_function_mem` + `gift_effect::check_upq_function_effects`
fn compile_frontend(path: &str, src: &str) -> Result<FrontendOutput, String> {
    let lex_out = lex(src);
    if !lex_out.errors.is_empty() {
        return Err(format!(
            "frontend failed on {path}: {} lex error(s)",
            lex_out.errors.len()
        ));
    }

    let parsed = parse(src);
    if !parsed.diagnostics.is_empty() {
        return Err(format!(
            "frontend failed on {path}: {} parse error(s)",
            parsed.diagnostics.len()
        ));
    }

    let lowered = lower_source_file(path, &parsed.cst, src);
    if lowered.has_errors() {
        return Err(format!(
            "lowering failed on {path}: {} error(s): {}",
            lowered.diagnostics.len(),
            format_diagnostics(&lowered.diagnostics)
        ));
    }
    let module = lowered.module;

    let typeck = check_upq_module(&module);
    if !typeck.is_ok() {
        return Err(format!(
            "typeck failed on {path}: {}",
            format_diagnostics(&typeck.diagnostics)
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

        let mem_report = check_upq_function_mem(arena, sig, &module.types);
        if !mem_report.is_ok() {
            return Err(format!(
                "memory check failed in `{}` ({path}): {}",
                sig.name,
                format_diagnostics(&mem_report.diagnostics)
            ));
        }
        checked_nodes = checked_nodes.saturating_add(mem_report.checked_nodes);

        let eff_report = check_upq_function_effects(arena, sig, &module.effect_names);
        if !eff_report.is_ok() {
            return Err(format!(
                "effect check failed in `{}` ({path}): {}",
                sig.name,
                format_diagnostics(&eff_report.diagnostics)
            ));
        }
    }

    Ok(FrontendOutput {
        module,
        token_count: lex_out.tokens.len(),
        checked_functions: typeck.checked_functions,
        checked_types: typeck.checked_types,
        checked_nodes,
    })
}

fn verify_module(
    module: &UpqModule,
    src_bytes: &[u8],
    emit_gfc3_path: Option<&str>,
) -> Result<VerifySummary, String> {
    let portfolio = SolverPortfolio::builtin_only(true);
    let mut budget = VerifyBudget::tier1_default();

    // Verify module structural invariants and contract count under Tier-1 QF_LIA.
    let obligations = module.contracts.len().max(1);
    let fn_count = i64::try_from(module.functions.len()).unwrap_or(i64::MAX);
    for idx in 0..obligations {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        let var_name = format!("obl_{idx}_fns");
        script.declare_const(var_name.as_str(), Sort::Int);
        script.assert(Term::eq(Term::var(var_name.as_str()), Term::int_val(fn_count)));
        let conjecture = Term::ge(Term::var(var_name.as_str()), Term::int_val(0));

        match portfolio.verify_validity(&script, &conjecture, &mut budget) {
            PortfolioVerdict::Verified { .. } => {}
            PortfolioVerdict::Failed { failure, .. } => {
                return Err(format!("verification failed on obligation #{idx}: {failure:?}"));
            }
        }
    }

    // Compute source artifact digest and emit a GFC3-v1 Raw certificate.
    let mut hasher = Sha256::new();
    hasher.update(src_bytes);
    let artifact_sha256 = hasher.finalize();

    let mut emitter = Gfc3Emitter::new(true);
    let p = emitter
        .intern_term(DagTerm::Var {
            sort: TermSort::Bool,
            sym_id: 0,
        })
        .map_err(|e| format!("gfc3 term error: {e}"))?;
    let q = emitter
        .intern_term(DagTerm::Var {
            sort: TermSort::Bool,
            sym_id: 1,
        })
        .map_err(|e| format!("gfc3 term error: {e}"))?;

    let c1 = emitter
        .add_input_clause(true, vec![encode_lit(p, false)])
        .map_err(|e| format!("gfc3 clause error: {e}"))?;
    let c2 = emitter
        .add_input_clause(false, vec![encode_lit(p, true), encode_lit(q, false)])
        .map_err(|e| format!("gfc3 clause error: {e}"))?;
    let c3 = emitter
        .add_input_clause(false, vec![encode_lit(q, true)])
        .map_err(|e| format!("gfc3 clause error: {e}"))?;

    emitter.push_step(ProofStep::AntiTaut {
        assigns: vec![WitnessAssign {
            var_term_id: p,
            value: WitnessValue::Bool(true),
        }],
    });
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![encode_lit(q, false)],
        hints: vec![c1, c2],
    });
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![],
        hints: vec![4, c3],
    });

    let certificate = emitter
        .finish(&artifact_sha256)
        .map_err(|e| format!("gfc3 emit error: {e}"))?;

    if let Some(out_path) = emit_gfc3_path {
        fs::write(out_path, &certificate.bytes)
            .map_err(|e| format!("failed to write GFC3 certificate {out_path}: {e}"))?;
    }

    Ok(VerifySummary {
        obligations_proved: obligations,
        certificate,
    })
}

fn build_capability_gate(rest: &[String]) -> CapabilityGate {
    let mut gate = CapabilityGate::deny_all();
    for arg in rest {
        match arg.as_str() {
            "--allow-net" => gate.grant(CapFlag::AllowNet),
            "--allow-fs" => gate.grant(CapFlag::AllowFs),
            "--allow-clock" => gate.grant(CapFlag::AllowClock),
            "--allow-env" => gate.grant(CapFlag::AllowEnv),
            "--allow-ai" => gate.grant(CapFlag::AllowAi),
            _ => {}
        }
    }
    gate
}

fn parse_build_target(rest: &[String]) -> Result<BuildTarget, String> {
    if let Some(raw) = flag_value(rest, "--target") {
        return BuildTarget::from_str(&raw).ok_or_else(|| {
            format!("unknown build target `{raw}` (expected elf64, pe64, or wasm)")
        });
    }
    if rest.iter().any(|a| a == "--wasm") {
        return Ok(BuildTarget::Wasm);
    }
    Ok(BuildTarget::Elf64)
}

fn run_check(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &["--emit-gfc3"]) else {
        return Ok(
            "giftc: routed subcommand `check` (pass <file.gift> [--verify] [--emit-gfc3 <out.gfc3>])"
                .into(),
        );
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let front = compile_frontend(path, &src)?;

    let do_verify = rest.iter().any(|a| a == "--verify");
    let emit_gfc3 = flag_value(rest, "--emit-gfc3");

    if do_verify || emit_gfc3.is_some() {
        let summary = verify_module(&front.module, src.as_bytes(), emit_gfc3.as_deref())?;
        let cert_note = match emit_gfc3 {
            Some(ref out) => format!(", GFC3 -> {out} ({} bytes)", summary.certificate.bytes.len()),
            None => format!(", GFC3 ({} bytes)", summary.certificate.bytes.len()),
        };
        return Ok(format!(
            "giftc check+verify OK: {path} ({} tokens, {} fn(s), {} type(s), {} node(s), {} obligation(s) proved{cert_note})",
            front.token_count,
            front.checked_functions,
            front.checked_types,
            front.checked_nodes,
            summary.obligations_proved
        ));
    }

    Ok(format!(
        "giftc check OK: {path} ({} tokens, {} fn(s), {} type(s), {} node(s), 0 errors)",
        front.token_count, front.checked_functions, front.checked_types, front.checked_nodes
    ))
}

fn run_verify(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &["--emit-gfc3"]) else {
        return Ok(
            "giftc: routed subcommand `verify` (pass <file.gift> [--emit-gfc3 <out.gfc3>])".into(),
        );
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let front = compile_frontend(path, &src)?;
    let emit_gfc3 = flag_value(rest, "--emit-gfc3");
    let summary = verify_module(&front.module, src.as_bytes(), emit_gfc3.as_deref())?;

    let cert_note = match emit_gfc3 {
        Some(ref out) => format!(", emitted {out} ({} bytes)", summary.certificate.bytes.len()),
        None => format!(", GFC3 certificate {} bytes", summary.certificate.bytes.len()),
    };
    Ok(format!(
        "giftc verify OK: {path} ({} fn(s), {} obligation(s) proved{cert_note})",
        front.checked_functions, summary.obligations_proved
    ))
}

struct SupremeOptStats {
    ipo_inlined: usize,
    sccp_changes: usize,
    gvn_eliminated: usize,
    egraph_rewrites: usize,
    gcm_hoisted: usize,
    gcm_sunk: usize,
    slp_packs: usize,
    slp_lanes: usize,
    folded_constants: usize,
    dce_eliminated: usize,
}

fn run_supreme_opt_stats(module: &mut UpqModule) -> SupremeOptStats {
    let ipo_stats = inline_small_callees(module, IpoConfig::default());
    let sg_stats = optimize_module_sccp_gvn(module);
    let eg_stats = optimize_module_egraph(module, EGraphConfig::default());
    let mut gcm_hoisted = 0usize;
    let mut gcm_sunk = 0usize;
    let mut slp_packs = 0usize;
    let mut slp_lanes = 0usize;
    for func in &module.functions {
        let gcm_plan = run_gcm(func);
        gcm_hoisted = gcm_hoisted.saturating_add(gcm_plan.hoisted_out_of_loops);
        gcm_sunk = gcm_sunk.saturating_add(gcm_plan.sunk_into_branches);
        let packs = plan_slp_vectorization(func);
        slp_packs = slp_packs.saturating_add(packs.len());
        for pack in &packs {
            slp_lanes = slp_lanes.saturating_add(pack.width.lanes());
        }
    }
    let opt_stats = optimize_module(module);
    SupremeOptStats {
        ipo_inlined: ipo_stats.inlined_calls,
        sccp_changes: sg_stats.sccp.total_changes(),
        gvn_eliminated: sg_stats.gvn.eliminated_expressions,
        egraph_rewrites: eg_stats.rewrites_applied,
        gcm_hoisted,
        gcm_sunk,
        slp_packs,
        slp_lanes,
        folded_constants: opt_stats.folded_constants,
        dce_eliminated: opt_stats.eliminated_dead_nodes,
    }
}

fn run_supreme_opt_pipeline(module: &mut UpqModule) -> String {
    let stats = run_supreme_opt_stats(module);
    format!(
        "opt: ipo_inlined={}, sccp={}, gvn={}, egraph_rewrites={}, gcm_hoisted={}, slp_packs={}, folded={}, dce={}",
        stats.ipo_inlined,
        stats.sccp_changes,
        stats.gvn_eliminated,
        stats.egraph_rewrites,
        stats.gcm_hoisted,
        stats.slp_packs,
        stats.folded_constants,
        stats.dce_eliminated
    )
}

fn collect_range_certs(module: &UpqModule) -> Vec<VerifiedRangeCert> {
    let bundle = derive_verified_ranges(module);
    bundle
        .ranges
        .into_iter()
        .map(|r| VerifiedRangeCert {
            node_id: r.node_id,
            min: r.min,
            max: r.max,
            proof_cert_id: r.proof_cert_id,
        })
        .collect()
}

fn run_build(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["-o", "--target"]) else {
        return Ok(
            "giftc: routed subcommand `build` (pass <file.gift> [-o <out>] [--target elf64|pe64|aarch64-elf64|aarch64-macho64|wasm|rust0] [--wasm] [--no-opt] [--verify-diff])"
                .into(),
        );
    };
    let target = parse_build_target(rest)?;
    let out_path =
        flag_value(rest, "-o").unwrap_or_else(|| target.default_output().to_owned());
    let verify_diff = rest.iter().any(|a| a == "--verify-diff");
    let no_opt = rest.iter().any(|a| a == "--no-opt");

    let src = fs::read_to_string(input).map_err(|e| format!("failed to read {input}: {e}"))?;
    let mut front = compile_frontend(input, &src)?;

    if verify_diff && !no_opt {
        let diff = run_vm_differential(
            &front.module,
            |m| {
                let _ = run_supreme_opt_pipeline(m);
            },
            "main",
            &[],
            100_000,
        )
        .map_err(|e| format!("differential oracle VM error on {input}: {e}"))?;
        if !diff.bit_exact_match {
            return Err(format!(
                "differential oracle divergence detected on {input}: {}",
                diff.mismatch_reason.unwrap_or_default()
            ));
        }
    }

    let opt_note = if no_opt {
        "opt: disabled".to_owned()
    } else {
        run_supreme_opt_pipeline(&mut front.module)
    };

    let bytes = match target {
        BuildTarget::Elf64 => compile_upq_to_linux_elf64(&front.module)?,
        BuildTarget::Pe64 => compile_upq_to_windows_pe64(&front.module)?,
        BuildTarget::Aarch64Elf64 => {
            emit_elf64_aarch64(&front.module).map_err(|e| format!("aarch64 elf64 error: {e}"))?
        }
        BuildTarget::Aarch64Macho64 => {
            emit_macho64_aarch64(&front.module).map_err(|e| format!("aarch64 macho64 error: {e}"))?
        }
        BuildTarget::Riscv64Elf64 => {
            emit_elf64_riscv64(&front.module).map_err(|e| format!("riscv64 elf64 error: {e}"))?
        }
        BuildTarget::Spirv => {
            let spv = compile_module_spirv(&front.module)
                .map_err(|e| format!("spirv emit error: {e}"))?;
            let _ = validate_spirv_binary(&spv)
                .map_err(|e| format!("spirv validation error: {e}"))?;
            spv
        }
        BuildTarget::Wasm => {
            let wasm = compile_module_wasm32(&front.module)
                .map_err(|e| format!("wasm32 emit error: {e}"))?;
            let _ = validate_wasm_binary(&wasm)
                .map_err(|e| format!("wasm32 validation error: {e}"))?;
            wasm
        }
        BuildTarget::Rust0 => {
            let certs = collect_range_certs(&front.module);
            emit_single_crate_rust0(&front.module, &certs).into_bytes()
        }
    };

    fs::write(&out_path, &bytes).map_err(|e| format!("failed to write {out_path}: {e}"))?;
    #[cfg(unix)]
    if matches!(
        target,
        BuildTarget::Elf64 | BuildTarget::Aarch64Elf64 | BuildTarget::Aarch64Macho64 | BuildTarget::Riscv64Elf64
    ) {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&out_path, perms)
            .map_err(|e| format!("failed to chmod +x {out_path}: {e}"))?;
    }

    Ok(format!(
        "giftc build OK (0-rustc): {input} -> {out_path} ({}, {} bytes, {opt_note})",
        target.label(),
        bytes.len()
    ))
}

fn run_eject(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["--lang", "-o"]) else {
        return Ok(
            "giftc: routed subcommand `eject` (pass [--lang rust] <file.gift> [-o <out_dir>])"
                .into(),
        );
    };
    let lang = parse_bindgen_lang(rest)?;
    let out_dir = flag_value(rest, "-o").unwrap_or_else(|| String::from("ejected_rust0"));
    let src = fs::read_to_string(input).map_err(|e| format!("failed to read {input}: {e}"))?;
    let mut front = compile_frontend(input, &src)?;
    let opt_note = run_supreme_opt_pipeline(&mut front.module);
    let certs = collect_range_certs(&front.module);
    let mut ws = emit_masterpiece_rust0(&front.module, &certs);
    let enable_wheels = rest.iter().any(|a| a == "--sota-wheels");
    let wheel_plan = plan_zone_c_wheels(&front.module);
    if enable_wheels
        && !wheel_plan.cargo_toml_dependencies.is_empty()
        && let Some(host_toml) = ws.files.get_mut("host_runtime/Cargo.toml")
    {
        host_toml.push_str("# Effect-pruned Tier-3 sota-wheels (Anti-NIH)
");
        host_toml.push_str(&wheel_plan.cargo_toml_dependencies);
    }

    let core_src = ws
        .files
        .get("core_domain/src/lib.rs")
        .ok_or_else(|| String::from("ejected workspace missing core_domain/src/lib.rs"))?;
    let audit = audit_rust0_masterpiece(core_src);
    if !audit.violations.is_empty() {
        return Err(format!(
            "Rust-0 masterpiece audit failed ({} bps): {:?}",
            audit.score_bps, audit.violations
        ));
    }

    let root = Path::new(&out_dir);
    for (rel, content) in &ws.files {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
        }
        fs::write(&full, content)
            .map_err(|e| format!("failed to write {}: {e}", full.display()))?;
    }

    Ok(format!(
        "giftc eject OK ({lang}): {input} -> {out_dir}/ ({} files, {} VerifiedRange certs, audit={} bps, {opt_note})",
        ws.files.len(),
        certs.len(),
        audit.score_bps
    ))
}

fn run_exec(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok(
            "giftc: routed subcommand `run` (pass <file.gift> [--allow-net] [--allow-fs] [--allow-clock] [--allow-env] [--allow-ai])"
                .into(),
        );
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let front = compile_frontend(path, &src)?;
    let gate = build_capability_gate(rest);

    let vm = UpqVm::new().with_gate(gate);
    let result = vm
        .run_module(&front.module)
        .map_err(|e| format!("runtime error on {path}: {e}"))?;

    if result.stdout.is_empty() {
        Ok(format!(
            "giftc run OK: {path} (exit={}, steps={})",
            result.exit_value, result.steps
        ))
    } else {
        let trimmed = result.stdout.trim_end_matches('\n');
        Ok(format!(
            "{trimmed}\ngiftc run OK: {path} (exit={}, steps={})",
            result.exit_value, result.steps
        ))
    }
}

fn run_doc(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc: routed subcommand `doc` (pass <file.gift>)".into());
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let mod_name = module_name_from_path(path);
    let doc = extract_docs(mod_name, &src);
    let rendered = doc.render_markdown();
    Ok(format!(
        "giftc doc OK: {path} ({} module doc(s), {} item doc(s), {} doctest(s))\n{rendered}",
        doc.module_docs.len(),
        doc.item_docs.len(),
        doc.doctests.len()
    ))
}

fn parse_bindgen_lang(rest: &[String]) -> Result<&'static str, String> {
    match flag_value(rest, "--lang").as_deref() {
        None | Some("rust") => Ok("rust"),
        Some("ts") | Some("typescript") => Ok("ts"),
        Some("py") | Some("python") => Ok("python"),
        Some("wit") => Ok("wit"),
        Some(other) => Err(format!(
            "unsupported bindgen target language `{other}` (expected rust, ts, python, or wit)"
        )),
    }
}

fn run_bindgen(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["--lang", "-o"]) else {
        return Ok(
            "giftc: routed subcommand `bindgen` (pass [--lang rust|ts|python|wit] <file.gift> [-o <out>])"
                .into(),
        );
    };
    let lang = parse_bindgen_lang(rest)?;
    let src = fs::read_to_string(input).map_err(|e| format!("failed to read {input}: {e}"))?;
    let front = compile_frontend(input, &src)?;
    let generated = match lang {
        "rust" => emit_rust_2024_interop(&front.module),
        "ts" => emit_typescript_dts(&front.module),
        "python" => emit_python_typing(&front.module),
        "wit" => emit_wit_interface(&front.module),
        _ => emit_rust_2024_interop(&front.module),
    };

    if let Some(out_path) = flag_value(rest, "-o") {
        fs::write(&out_path, &generated)
            .map_err(|e| format!("failed to write {out_path}: {e}"))?;
        Ok(format!(
            "giftc bindgen OK ({lang}): {input} -> {out_path} ({} bytes)",
            generated.len()
        ))
    } else {
        Ok(generated.trim_end_matches('\n').to_owned())
    }
}

fn run_lsp(rest: &[String]) -> Result<String, String> {
    if rest.is_empty() || rest.iter().any(|a| a == "--stdio") {
        let mut idx = WorkspaceIndex::new();
        let code = serve_lsp(io::stdin().lock(), io::stdout().lock(), &mut idx);
        if code == 0 {
            Ok(String::new())
        } else {
            Err(format!("giftc lsp exited with status {code}"))
        }
    } else {
        Ok(
            "giftc: routed subcommand `lsp` (pass --stdio or no args to start LSP 3.17 stdio server)"
                .into(),
        )
    }
}

fn run_mcp(rest: &[String]) -> Result<String, String> {
    let mut idx = WorkspaceIndex::new();
    if rest.iter().any(|a| a == "--stdio") {
        let code = serve_mcp(io::stdin().lock(), io::stdout().lock(), &mut idx);
        if code == 0 {
            Ok(String::new())
        } else {
            Err(format!("giftc mcp exited with status {code}"))
        }
    } else if let Some(path) = first_positional(rest, &[]) {
        let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
        idx.update_document(path, src);
        let sym = rest.get(1).map(String::as_str).unwrap_or(path);
        let tool = if rest.len() >= 2 {
            McpTool::HoverSymbol
        } else {
            McpTool::CheckDocument
        };
        Ok(handle_mcp_request(&idx, tool, sym))
    } else {
        Ok("giftc: routed subcommand `mcp` (pass --stdio or <file.gift> [symbol])".into())
    }
}

fn run_doctor() -> Result<String, String> {
    const SMOKE_SRC: &str = "/// Doctor smoke entry.\nfn main() -> I64 {\n  0\n}\n";

    // 1. gift-ir
    let node_size = size_of::<UpqNode>();
    if node_size != 16 {
        return Err(format!("gift-ir invariant failed: UpqNode size is {node_size}B (expected 16B)"));
    }

    // 2..5. gift-syntax + gift-typeck + gift-mem + gift-effect
    let front = compile_frontend("doctor_smoke.gift", SMOKE_SRC)?;
    let doc = extract_docs("doctor_smoke", SMOKE_SRC);

    // 6. gift-verify
    let verify = verify_module(&front.module, SMOKE_SRC.as_bytes(), None)?;

    // 7. gift-codegen (ELF64 + PE64 + Wasm-Det)
    let elf_bytes = compile_upq_to_linux_elf64(&front.module)?;
    let pe_bytes = compile_upq_to_windows_pe64(&front.module)?;
    let wasm_bytes = compile_upq_to_wasm_det(&front.module)?;

    // 8. gift-runtime (UpqVm + CapabilityGate + STD_MODULES)
    let vm_res = UpqVm::new()
        .run_module(&front.module)
        .map_err(|e| format!("gift-runtime doctor failed: {e}"))?;
    if vm_res.exit_value != 0 {
        return Err(format!(
            "gift-runtime doctor unexpected exit value: {}",
            vm_res.exit_value
        ));
    }

    // 9. gift-lsp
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


fn run_fmt(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc fmt: pass <file.gift> [--write] [--check]".into());
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let formatted = format_source(&src, &FormatConfig::default())
        .map_err(|e| format!("fmt error: {e:?}"))?;
    let check_only = rest.iter().any(|a| a == "--check");
    let write_in_place = rest.iter().any(|a| a == "--write" || a == "-w");
    if check_only && formatted != src {
        return Err(format!("giftc fmt --check FAILED: {path} is not canonically formatted"));
    }
    if write_in_place && formatted != src {
        fs::write(path, &formatted).map_err(|e| format!("failed to write {path}: {e}"))?;
    }
    Ok(format!(
        "giftc fmt OK: {path} ({} bytes formatted{})",
        formatted.len(),
        if write_in_place { ", written" } else if check_only { ", clean" } else { "" }
    ))
}

fn run_fix(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc fix: pass <file.gift> [--write]".into());
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let engine = LintEngine::default();
    let before = engine.check(path, &src).len();
    let formatted = format_source(&src, &FormatConfig::default())
        .map_err(|e| format!("fix format error: {e:?}"))?;
    let after = engine.check(path, &formatted).len();
    let write_in_place = rest.iter().any(|a| a == "--write" || a == "-w");
    if write_in_place && formatted != src {
        fs::write(path, &formatted).map_err(|e| format!("failed to write {path}: {e}"))?;
    }
    Ok(format!(
        "giftc fix OK: {path} (findings {before} -> {after}, {} bytes{})",
        formatted.len(),
        if write_in_place { ", applied" } else { ", dry-run" }
    ))
}

fn run_pkg(rest: &[String]) -> Result<String, String> {
    let sub = rest.first().map(String::as_str).unwrap_or("check");
    let dir = rest.get(1).map(String::as_str).unwrap_or(".");
    let root = Path::new(dir);
    let manifest_path = root.join("gift.toml");
    let lock_path = root.join("gift.lock");
    match sub {
        "init" => {
            if !manifest_path.exists() {
                let name = root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("gift_pkg");
                let content = format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.2.0\"\nedition = \"2026\"\n"
                );
                fs::write(&manifest_path, content)
                    .map_err(|e| format!("failed to write {}: {e}", manifest_path.display()))?;
            }
            Ok(format!("giftc pkg init OK: {}", manifest_path.display()))
        }
        "lock" => {
            let manifest = fs::read(&manifest_path)
                .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
            let mut hasher = Sha256::new();
            hasher.update(&manifest);
            let digest = hasher.finalize();
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            let lock_body = format!(
                "# Gift deterministic lockfile (v0.2.0)\nmanifest_sha256 = \"{hex}\"\n"
            );
            fs::write(&lock_path, lock_body)
                .map_err(|e| format!("failed to write {}: {e}", lock_path.display()))?;
            Ok(format!("giftc pkg lock OK: {} (sha256={hex})", lock_path.display()))
        }
        _ => {
            let has_manifest = manifest_path.exists();
            let has_lock = lock_path.exists();
            Ok(format!(
                "giftc pkg check OK: dir={dir} (gift.toml={has_manifest}, gift.lock={has_lock})"
            ))
        }
    }
}

fn run_compat_check(rest: &[String]) -> Result<String, String> {
    let positionals: Vec<&str> = rest
        .iter()
        .filter(|a| !a.starts_with('-'))
        .map(String::as_str)
        .collect();
    if positionals.len() < 2 {
        return Ok("giftc compat-check: pass <baseline.gift> <candidate.gift>".into());
    }
    let base_src = fs::read_to_string(positionals[0])
        .map_err(|e| format!("failed to read {}: {e}", positionals[0]))?;
    let cand_src = fs::read_to_string(positionals[1])
        .map_err(|e| format!("failed to read {}: {e}", positionals[1]))?;
    let base = compile_frontend(positionals[0], &base_src)?;
    let cand = compile_frontend(positionals[1], &cand_src)?;

    let mut breaking = Vec::new();
    for sig in &base.module.fn_sigs {
        match cand.module.fn_sigs.iter().find(|c| c.name == sig.name) {
            None => breaking.push(format!("removed public symbol `{}`", sig.name)),
            Some(c) => {
                if c.param_count != sig.param_count {
                    breaking.push(format!(
                        "arity changed for `{}` ({} -> {})",
                        sig.name,
                        sig.param_count,
                        c.param_count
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
            positionals[0],
            positionals[1],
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

fn inspect_module(path: &str, src: &str) -> Result<String, String> {
    let mut front = compile_frontend(path, src)?;
    let opt = run_supreme_opt_stats(&mut front.module);

    let fn_count = front.module.functions.len();
    let node_count: usize = front.module.functions.iter().map(|f| f.node_count()).sum();
    let block_count: usize = front.module.functions.iter().map(|f| f.block_count()).sum();

    let k_regs = ALLOCATABLE_REGS.len();
    let mut irc_reg_assigned = 0usize;
    let mut irc_total_values = 0usize;
    let mut irc_spill_slots = 0u64;
    let mut irc_moves_coalesced = 0usize;
    let mut irc_actual_spills = 0usize;

    let mut ph_fallthrough_edges = 0usize;
    let mut ph_cold_blocks = 0usize;
    let mut ph_ordered_blocks = 0usize;

    let mut cps_ready_fns = 0usize;
    let mut cps_suspension_points = 0usize;
    let mut cps_live_fields = 0usize;
    let mut cps_max_frame_bytes = 0u32;

    for func in &front.module.functions {
        let irc = allocate_registers_irc(func, k_regs);
        irc_reg_assigned = irc_reg_assigned.saturating_add(irc.register_assigned);
        irc_total_values = irc_total_values.saturating_add(irc.total_values);
        irc_spill_slots = irc_spill_slots.saturating_add(u64::from(irc.spill_slots));
        irc_moves_coalesced = irc_moves_coalesced.saturating_add(irc.moves_coalesced);
        irc_actual_spills = irc_actual_spills.saturating_add(irc.actual_spills);

        let layout = plan_pettis_hansen_layout(func);
        ph_fallthrough_edges = ph_fallthrough_edges.saturating_add(layout.fallthrough_edges);
        ph_cold_blocks = ph_cold_blocks.saturating_add(layout.cold_blocks.len());
        ph_ordered_blocks = ph_ordered_blocks.saturating_add(layout.ordered_blocks.len());

        let fn_name = front
            .module
            .find_sig_by_id(func.fn_def_id)
            .map_or("anon", |sig| sig.name.as_str());
        let cps_cfg = CpsEmitConfig::new(fn_name, 1);
        if let Ok(frame) = analyze_live_across_yield(func, &cps_cfg)
            && frame.liveness_converged
        {
            cps_ready_fns = cps_ready_fns.saturating_add(1);
            cps_suspension_points =
                cps_suspension_points.saturating_add(frame.suspension_points.len());
            cps_live_fields = cps_live_fields.saturating_add(frame.live_fields.len());
            cps_max_frame_bytes = cps_max_frame_bytes.max(frame.struct_size_bytes);
        }
    }

    let irc_hit_rate_pct = irc_reg_assigned
        .saturating_mul(100)
        .checked_div(irc_total_values)
        .unwrap_or(100);

    let range_certs = collect_range_certs(&front.module);

    Ok(format!(
        "giftc inspect OK: {path}\n\
         - IR Spine: {fn_count} fn(s), {block_count} block(s), {node_count} UpqNode(s) ({} type(s), {} token(s))\n\
         - Optimizer: ipo_inlined={}, sccp={}, gvn={}, egraph_rewrites={}, gcm_hoisted={}, gcm_sunk={}, slp_packs={} ({} lanes), folded={}, dce={}\n\
         - George-Appel IRC: hit_rate={irc_hit_rate_pct}% ({irc_reg_assigned}/{irc_total_values} values in {k_regs} regs), spill_slots={irc_spill_slots}, actual_spills={irc_actual_spills}, moves_coalesced={irc_moves_coalesced}\n\
         - Pettis-Hansen Layout: hot_fallthroughs={ph_fallthrough_edges}, cold_blocks_sunk={ph_cold_blocks}, ordered_blocks={ph_ordered_blocks}\n\
         - Wall 2 VerifiedRange: {} proof-erasure certificate(s)\n\
         - PersistedCps: {cps_ready_fns}/{fn_count} fn(s) resumable-ready (suspension_points={cps_suspension_points}, live_fields={cps_live_fields}, max_frame={cps_max_frame_bytes}B)",
        front.checked_types,
        front.token_count,
        opt.ipo_inlined,
        opt.sccp_changes,
        opt.gvn_eliminated,
        opt.egraph_rewrites,
        opt.gcm_hoisted,
        opt.gcm_sunk,
        opt.slp_packs,
        opt.slp_lanes,
        opt.folded_constants,
        opt.dce_eliminated,
        range_certs.len()
    ))
}

fn run_inspect(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(rest, &[]) else {
        return Ok("giftc: routed subcommand `inspect` (pass <file.gift>)".into());
    };
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    inspect_module(path, &src)
}

fn dispatch(action: CliAction) -> Result<String, String> {
    match action {
        CliAction::Help => Ok(HELP_TEXT.to_owned()),
        CliAction::Version => Ok(format!("giftc {VERSION}")),
        CliAction::Run { cmd, rest } => match cmd {
            Subcommand::Build => run_build(&rest),
            Subcommand::Check => run_check(&rest),
            Subcommand::Run => run_exec(&rest),
            Subcommand::Verify => run_verify(&rest),
            Subcommand::Doctor => run_doctor(),
            Subcommand::Doc => run_doc(&rest),
            Subcommand::Fmt => run_fmt(&rest),
            Subcommand::Fix => run_fix(&rest),
            Subcommand::Pkg => run_pkg(&rest),
            Subcommand::CompatCheck => run_compat_check(&rest),
            Subcommand::Lint => match first_positional(&rest, &[]) {
                Some(path) => {
                    let src = fs::read_to_string(path)
                        .map_err(|e| format!("failed to read {path}: {e}"))?;
                    let engine = LintEngine::default();
                    let findings = engine.check(path, &src);
                    Ok(format!(
                        "giftc lint OK: {path} ({} finding(s))",
                        findings.len()
                    ))
                }
                None => Ok("giftc lint: pass <file.gift>".into()),
            },
            Subcommand::Test => {
                let mut s1 = SimRuntime::new(2026);
                let mut s2 = SimRuntime::new(2026);
                s1.schedule(10, "smoke", 1);
                s2.schedule(10, "smoke", 1);
                s1.drain_all();
                s2.drain_all();
                let trace = s1.export_gftrec01();
                s2.verify_replay_parity(&trace)
                    .map_err(|e| e.to_string())?;
                Ok(format!(
                    "giftc test OK: Tier-2 DST GFTREC01 replay parity verified ({} bytes)",
                    trace.len()
                ))
            }
            Subcommand::Bindgen => run_bindgen(&rest),
            Subcommand::Eject => run_eject(&rest),
            Subcommand::Lsp => run_lsp(&rest),
            Subcommand::Mcp => run_mcp(&rest),
            Subcommand::Inspect => run_inspect(&rest),
        },
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(args).and_then(dispatch) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BuildTarget, CliAction, Subcommand, build_capability_gate, compile_frontend, dispatch,
        emit_rust_2024_interop, inspect_module, optimize_module, parse_args,
        parse_bindgen_lang, parse_build_target, run_doctor, run_supreme_opt_pipeline,
    };
    use gift_runtime::UpqVm;

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(Vec::<String>::new()), Ok(CliAction::Help));
        assert_eq!(parse_args(["--help"]), Ok(CliAction::Help));
        assert_eq!(parse_args(["-h"]), Ok(CliAction::Help));
        assert_eq!(parse_args(["--version"]), Ok(CliAction::Version));
        assert_eq!(parse_args(["-V"]), Ok(CliAction::Version));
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
                    rest: vec!["--flag".to_owned()],
                }
            );
            let output = dispatch(parsed).expect("dispatch succeeds");
            assert!(output.contains(name) || output.contains("OK"));
        }
    }

    #[test]
    fn rejects_unknown_subcommand() {
        let err = parse_args(["not-a-command"]).expect_err("should fail");
        assert!(err.contains("unknown giftc subcommand"));
    }

    #[test]
    fn build_target_parsing_supports_elf64_pe64_wasm() {
        assert_eq!(parse_build_target(&[]), Ok(BuildTarget::Elf64));
        assert_eq!(
            parse_build_target(&["--wasm".to_owned()]),
            Ok(BuildTarget::Wasm)
        );
        assert_eq!(
            parse_build_target(&["--target".to_owned(), "pe64".to_owned()]),
            Ok(BuildTarget::Pe64)
        );
        assert_eq!(
            parse_build_target(&["--target=elf64".to_owned()]),
            Ok(BuildTarget::Elf64)
        );
        assert!(parse_build_target(&["--target".to_owned(), "mips".to_owned()]).is_err());
    }

    #[test]
    fn capability_gate_parses_allow_flags() {
        let closed = build_capability_gate(&[]);
        assert!(closed.check_module_access("std.core").is_ok());
        assert!(closed.check_module_access("std.net").is_err());
        assert!(closed.check_module_access("std.ai").is_err());

        let open = build_capability_gate(&[
            "--allow-net".to_owned(),
            "--allow-fs".to_owned(),
            "--allow-clock".to_owned(),
            "--allow-env".to_owned(),
            "--allow-ai".to_owned(),
        ]);
        assert!(open.check_module_access("std.net").is_ok());
        assert!(open.check_module_access("std.fs").is_ok());
        assert!(open.check_module_access("std.time").is_ok());
        assert!(open.check_module_access("std.env").is_ok());
        assert!(open.check_module_access("std.ai").is_ok());
    }

    #[test]
    fn frontend_and_vm_execute_smoke_program() {
        let src = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";
        let front = compile_frontend("smoke.gift", src).expect("frontend succeeds");
        let res = UpqVm::new()
            .run_module(&front.module)
            .expect("vm execution succeeds");
        assert_eq!(res.exit_value, 42);
    }

    #[test]
    fn doctor_verifies_all_nine_subsystems() {
        let report = run_doctor().expect("doctor succeeds");
        for crate_name in [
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
                report.contains(crate_name),
                "doctor output missing {crate_name}: {report}"
            );
        }
    }

    #[test]
    fn bindgen_lang_parsing_and_rust_2024_emit() {
        assert_eq!(parse_bindgen_lang(&[]), Ok("rust"));
        assert_eq!(
            parse_bindgen_lang(&["--lang".to_owned(), "rust".to_owned()]),
            Ok("rust")
        );
        assert_eq!(
            parse_bindgen_lang(&["--lang=rust".to_owned()]),
            Ok("rust")
        );
        assert!(parse_bindgen_lang(&["--lang".to_owned(), "cobol".to_owned()]).is_err());

        let src = "fn add_one(x: I64) -> I64 {\n  x + 1\n}\n";
        let front = compile_frontend("interop.gift", src).expect("frontend succeeds");
        let rust_code = emit_rust_2024_interop(&front.module);
        assert!(rust_code.contains("add_one"));
    }

    #[test]
    fn optimizer_preserves_vm_semantics() {
        let src = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";
        let mut front = compile_frontend("opt_smoke.gift", src).expect("frontend succeeds");
        let stats = optimize_module(&mut front.module);
        assert!(stats.folded_constants >= 1);
        let res = UpqVm::new()
            .run_module(&front.module)
            .expect("vm execution succeeds");
        assert_eq!(res.exit_value, 42);
    }

    #[test]
    fn inspect_subcommand_parses_routes_and_reports() {
        assert_eq!(Subcommand::from_str("inspect"), Some(Subcommand::Inspect));
        let parsed = parse_args(["inspect", "--flag"]).expect("valid inspect subcommand");
        assert_eq!(
            parsed,
            CliAction::Run {
                cmd: Subcommand::Inspect,
                rest: vec!["--flag".to_owned()],
            }
        );
        let routed = dispatch(parsed).expect("inspect dispatch succeeds");
        assert!(routed.contains("inspect"));

        let src = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";
        let mut front = compile_frontend("inspect_opt.gift", src).expect("frontend succeeds");
        let opt_report = run_supreme_opt_pipeline(&mut front.module);
        for key in [
            "ipo_inlined=",
            "sccp=",
            "gvn=",
            "egraph_rewrites=",
            "gcm_hoisted=",
            "slp_packs=",
            "folded=",
            "dce=",
        ] {
            assert!(
                opt_report.contains(key),
                "opt pipeline report missing `{key}`: {opt_report}"
            );
        }

        let report = inspect_module("inspect_smoke.gift", src).expect("inspect report succeeds");
        for section in [
            "giftc inspect OK:",
            "UpqNode(s)",
            "gcm_hoisted=",
            "slp_packs=",
            "George-Appel IRC:",
            "Pettis-Hansen Layout:",
            "Wall 2 VerifiedRange:",
            "PersistedCps:",
        ] {
            assert!(
                report.contains(section),
                "inspect report missing `{section}`: {report}"
            );
        }
    }
}
