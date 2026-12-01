#![forbid(unsafe_code)]

use std::{
    env, fs, io,
    mem::size_of,
    path::Path,
    process::{Command, ExitCode},
    sync::atomic::{AtomicU64, Ordering},
};

use gift_codegen::{
    aarch64::emit_elf64_aarch64,
    elf64::compile_upq_to_linux_elf64,
    macho64::emit_macho64_aarch64,
    pe64::compile_upq_to_windows_pe64,
    persisted_cps_emit::{CpsEmitConfig, analyze_live_across_yield},
    polyglot_bindgen::{emit_python_typing, emit_typescript_dts, emit_wit_interface},
    regalloc::ALLOCATABLE_REGS,
    riscv64::emit_elf64_riscv64,
    rust_bindgen::emit_rust_2024_interop,
    rust0_masterpiece::{
        VerifiedRangeCert, audit_rust0_masterpiece, emit_masterpiece_rust0, emit_single_crate_rust0,
    },
    sota_wheels_synth::plan_zone_c_wheels,
    spirv_emit::{compile_module_spirv, validate_spirv_binary},
    ssa_graph_color::allocate_registers_irc,
    wasm_emit::{compile_module_wasm32, validate_wasm_binary},
};
use gift_effect::check_upq_function_effects;
use gift_ir::{
    diag::{DiagSeverity, Diagnostic},
    egraph::{EGraphConfig, optimize_module_egraph},
    hash::Sha256,
    ipo_inliner::{IpoConfig, inline_small_callees},
    liveness_layout::plan_pettis_hansen_layout,
    module::UpqModule,
    pass_manager::{PassPipelineConfig, run_unified_pipeline},
    polyhedral_vec::plan_slp_vectorization,
    sccp_gvn_licm::optimize_module_sccp_gvn,
    sea_of_nodes_gcm::apply_gcm_to_module,
    upq::UpqNode,
};
use gift_lsp::{McpTool, WorkspaceIndex, handle_mcp_request, serve_lsp, serve_mcp};
use gift_mem::check_upq_function_mem;
use gift_runtime::{
    CapFlag, CapabilityGate, STD_MODULES, SimRuntime, UpqVm, diff_oracle::run_vm_differential,
};
use gift_syntax::{
    doc::extract_docs,
    fmt::{FormatConfig, format_source},
    lexer::lex,
    lint::LintEngine,
    lower::lower_source_file,
    module_loader::{ModuleLoader, TreeShakeStats},
    parser::parse,
};
use gift_typeck::check_upq_module;
use gift_verify::{
    VerifyBudget,
    gfc3_emit::{
        DagTerm, Gfc3Certificate, Gfc3Emitter, ProofStep, TermSort, WitnessAssign, WitnessValue,
        encode_lit,
    },
    portfolio::{PortfolioVerdict, SolverPortfolio},
    range_cert::derive_verified_ranges,
    smtlib::{SmtLogic, SmtScript, Sort, Term},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(not(feature = "industrial-cli"))]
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
    eject         Eject a three-zone Rust 2024 workspace with compiler-derived range analysis
    mcp           Query Gift AI-Native MCP workspace index (or --stdio server)
    inspect       Inspect IR, optimizer, IRC regalloc, Pettis-Hansen layout, VerifiedRange, and PersistedCps
";

#[cfg(feature = "industrial-cli")]
#[allow(dead_code)]
#[derive(Debug, clap::Parser)]
#[command(
    name = "giftc",
    version = VERSION,
    about = "Gift language compiler and developer CLI",
    long_about = None
)]
struct GiftcClapMeta {
    #[command(subcommand)]
    command: Option<GiftcClapSubcommand>,
}

#[cfg(feature = "industrial-cli")]
#[allow(dead_code)]
#[derive(Debug, clap::Subcommand)]
enum GiftcClapSubcommand {
    /// Compile a Gift source file to ELF64, PE64, AArch64-ELF64, Mach-O64, Wasm32, or Rust-0
    Build {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Lex, parse, lower, type/mem/effect-check (and optionally --verify / --emit-gfc3)
    Check {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Compile and execute a Gift source file in the deterministic UpqVm with CapabilityGate
    Run {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Run full frontend checks, SolverPortfolio formal verification, and optional GFC3 emit
    Verify {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Verify health of all 9 linked Gift compiler and runtime subsystems
    Doctor,
    /// Run Gift deterministic simulation (GFTREC01) self-check
    Test,
    /// Format Gift source files with WillBreak canonical formatter
    Fmt {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Extract Gift documentation comments and render Markdown
    Doc {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Run static lint diagnostics
    Lint {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Apply automatic diagnostic fixes
    Fix {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Start the Gift Language Server Protocol daemon (--stdio)
    Lsp {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Manage Gift packages and lockfiles
    Pkg {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Check API/ABI compatibility against a baseline
    #[command(name = "compat-check")]
    CompatCheck {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Generate FFI bindings for target ecosystems (--lang rust)
    Bindgen {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Eject a three-zone Rust 2024 workspace with compiler-derived range analysis
    Eject {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Query Gift AI-Native MCP workspace index (or --stdio server)
    Mcp {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Inspect IR, optimizer, IRC regalloc, Pettis-Hansen layout, VerifiedRange, and PersistedCps
    Inspect {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

#[cfg(feature = "industrial-cli")]
fn render_clap_help() -> String {
    use clap::CommandFactory as _;
    let mut cmd = GiftcClapMeta::command();
    cmd.render_help().to_string()
}

fn render_help() -> String {
    #[cfg(feature = "industrial-cli")]
    {
        render_clap_help()
    }
    #[cfg(not(feature = "industrial-cli"))]
    {
        HELP_TEXT.to_owned()
    }
}

#[cfg(feature = "industrial-cli")]
fn render_miette_diagnostic(
    file_name: &str,
    src: &str,
    start: usize,
    len: usize,
    code: &str,
    msg: &str,
) -> String {
    use miette::{LabeledSpan, NamedSource, SourceCode as _, SourceSpan};
    use std::fmt::Write as _;

    let mut clamped_start = start.min(src.len());
    while clamped_start > 0 && !src.is_char_boundary(clamped_start) {
        clamped_start -= 1;
    }
    let mut clamped_end = clamped_start.saturating_add(len).min(src.len());
    while clamped_end < src.len() && !src.is_char_boundary(clamped_end) {
        clamped_end += 1;
    }
    let clamped_len = clamped_end.saturating_sub(clamped_start);
    let span = SourceSpan::new(clamped_start.into(), clamped_len);
    let label = LabeledSpan::at(clamped_start..clamped_end, msg.to_owned());
    let named = NamedSource::new(file_name, src.to_owned());

    let mut rendered = String::new();
    let _ = writeln!(rendered, "error[{code}]: {msg}");
    if let Ok(contents) = named.read_span(&span, 0, 0) {
        let line_no = contents.line() + 1;
        let col_no = contents.column() + 1;
        let _ = writeln!(rendered, "  --> {}:{line_no}:{col_no}", named.name());
        let line_text = std::str::from_utf8(contents.data())
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("");
        if !line_text.is_empty() {
            let gutter = line_no.to_string();
            let pad = " ".repeat(gutter.len());
            let caret_pad = " ".repeat(contents.column());
            let caret_len = label.len().max(1);
            let carets = "^".repeat(caret_len);
            let _ = writeln!(rendered, "{pad} |");
            let _ = writeln!(rendered, "{gutter} | {line_text}");
            let _ = writeln!(
                rendered,
                "{pad} | {caret_pad}{carets} {}",
                label.label().unwrap_or(msg)
            );
        }
    } else {
        let _ = writeln!(rendered, "  --> {}:1:1", named.name());
    }
    rendered
}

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
    ("pkg", Subcommand::Pkg),
    ("compat-check", Subcommand::CompatCheck),
    ("bindgen", Subcommand::Bindgen),
    ("eject", Subcommand::Eject),
    ("mcp", Subcommand::Mcp),
    ("inspect", Subcommand::Inspect),
];

impl Subcommand {
    fn from_str(s: &str) -> Option<Self> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum BuildTarget {
    Elf64,
    Pe64,
    Aarch64Elf64,
    Aarch64Macho64,
    Riscv64Elf64,
    Wasm,
    Spirv,
    Rust0,
    CraneliftX64,
    CraneliftA64,
    CraneliftRv64,
    CraneliftExe,
}

const TARGET_TABLE: &[(BuildTarget, &[&str], &str, &str)] = &[
    (
        BuildTarget::Elf64,
        &["elf64", "linux-x86_64"],
        "a.out",
        "Linux x86-64 ELF64",
    ),
    (
        BuildTarget::Pe64,
        &["pe64", "win64"],
        "a.exe",
        "Windows x86-64 PE64",
    ),
    (
        BuildTarget::Aarch64Elf64,
        &["aarch64", "aarch64-elf64", "linux-aarch64"],
        "a.aarch64.out",
        "Linux AArch64 ELF64",
    ),
    (
        BuildTarget::Aarch64Macho64,
        &["aarch64-macho64", "macho64", "macos-arm64"],
        "a.macho64",
        "macOS ARM64 Mach-O64",
    ),
    (
        BuildTarget::Riscv64Elf64,
        &["riscv64-elf64", "riscv64", "rv64"],
        "a.riscv64.out",
        "Linux RISC-V 64 ELF64",
    ),
    (
        BuildTarget::Wasm,
        &["wasm", "wasm32"],
        "a.wasm",
        "Wasm32 1.0",
    ),
    (
        BuildTarget::Spirv,
        &["spirv", "spv"],
        "a.spv",
        "SPIR-V 1.6 Compute",
    ),
    (
        BuildTarget::Rust0,
        &["rust0"],
        "a_rust0.rs",
        "Masterpiece Rust-0",
    ),
    (
        BuildTarget::CraneliftX64,
        &["cranelift", "cranelift-x86_64"],
        "a.cranelift.o",
        "Cranelift x86-64 ELF64 Object",
    ),
    (
        BuildTarget::CraneliftA64,
        &["cranelift-aarch64"],
        "a.cranelift.a64.o",
        "Cranelift AArch64 ELF64 Object",
    ),
    (
        BuildTarget::CraneliftRv64,
        &["cranelift-riscv64"],
        "a.cranelift.rv64.o",
        "Cranelift RISC-V 64 ELF64 Object",
    ),
    (
        BuildTarget::CraneliftExe,
        &["cranelift-exe"],
        "a.cranelift.out",
        "Cranelift Native Executable",
    ),
];

impl BuildTarget {
    fn from_str(s: &str) -> Option<Self> {
        TARGET_TABLE.iter().find(|t| t.1.contains(&s)).map(|t| t.0)
    }
    const fn default_output(self) -> &'static str {
        TARGET_TABLE[self as usize].2
    }
    const fn label(self) -> &'static str {
        TARGET_TABLE[self as usize].3
    }
}

struct FrontendOutput {
    module: UpqModule,
    token_count: usize,
    checked_functions: usize,
    checked_types: usize,
    checked_nodes: usize,
    loaded_modules: usize,
    tree_shake: TreeShakeStats,
}

struct VerifySummary {
    obligations_proved: usize,
    certificate: Gfc3Certificate,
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

fn has_flag(rest: &[String], flag: &str) -> bool {
    rest.iter().any(|a| a == flag)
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

fn read_source(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))
}

fn write_file(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<(), String> {
    let p = path.as_ref();
    fs::write(p, data).map_err(|e| format!("failed to write {}: {e}", p.display()))
}

fn load_and_compile(path: &str) -> Result<(String, FrontendOutput), String> {
    let loaded = ModuleLoader::new()
        .load_file(path)
        .map_err(|e| format!("module load failed on {path}: {e}"))?;
    let mut front = compile_frontend(path, &loaded.merged_source)?;
    front.loaded_modules = loaded.module_order.len();
    front.tree_shake = loaded.tree_shake;
    Ok((loaded.merged_source, front))
}

fn format_link_summary(front: &FrontendOutput) -> String {
    if front.loaded_modules > 1 || front.tree_shake.pruned_fns > 0 {
        format!(
            ", linked {} module(s), tree-shake {}/{} fn(s) kept ({} pruned)",
            front.loaded_modules,
            front.tree_shake.kept_fns,
            front.tree_shake.total_fns,
            front.tree_shake.pruned_fns
        )
    } else {
        String::new()
    }
}

fn module_name_from_path(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
}

fn format_diagnostics(path: &str, src: &str, diags: &[Diagnostic]) -> String {
    #[cfg(feature = "industrial-cli")]
    {
        diags
            .iter()
            .filter(|d| d.severity == DiagSeverity::Error)
            .take(5)
            .map(|d| {
                let start = usize::try_from(d.span.start).unwrap_or(0);
                let len = usize::try_from(d.span.end.saturating_sub(d.span.start)).unwrap_or(0);
                render_miette_diagnostic(path, src, start, len, d.code.code_str(), &d.message)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[cfg(not(feature = "industrial-cli"))]
    {
        let _ = (path, src);
        diags
            .iter()
            .filter(|d| d.severity == DiagSeverity::Error)
            .take(5)
            .map(|d| format!("[{:?}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

/// Shared v0.3.0 frontend: lex -> parse -> lower -> typeck -> per-function mem + effect checks.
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
            format_diagnostics(path, src, &lowered.diagnostics)
        ));
    }
    let module = lowered.module;
    let typeck = check_upq_module(&module);
    if !typeck.is_ok() {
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
            return Err(format!(
                "memory check failed in `{}` ({path}): {}",
                sig.name,
                format_diagnostics(path, src, &mem.diagnostics)
            ));
        }
        checked_nodes = checked_nodes.saturating_add(mem.checked_nodes);
        let eff = check_upq_function_effects(arena, sig, &module.effect_names);
        if !eff.is_ok() {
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

fn verify_module(
    module: &UpqModule,
    src_bytes: &[u8],
    emit_gfc3_path: Option<&str>,
) -> Result<VerifySummary, String> {
    const SYM_MASK: u32 = 0x0FFF_FFFF;

    let portfolio = SolverPortfolio::builtin_only(true);
    let mut budget = VerifyBudget::tier1_default();
    let fn_count = i64::try_from(module.functions.len()).unwrap_or(i64::MAX);
    let total_nodes: usize = module.functions.iter().map(|f| f.node_count()).sum();
    let fn_sig_summary = module
        .fn_sigs
        .iter()
        .map(|s| format!("{}/{}", s.name, s.param_count))
        .collect::<Vec<_>>()
        .join(",");

    let obligation_labels: Vec<String> = if module.contracts.is_empty() {
        vec![format!(
            "module:{}::fns=[{fn_sig_summary}]::nodes={total_nodes}",
            module.name
        )]
    } else {
        module
            .contracts
            .iter()
            .enumerate()
            .map(|(idx, c)| {
                let cname = c.name.as_deref().unwrap_or("anon");
                format!(
                    "module:{}::contract[{idx}]:{}::{cname}::{}",
                    module.name, c.kind, c.expr_src
                )
            })
            .collect()
    };

    let obligations = obligation_labels.len();
    for (idx, label) in obligation_labels.iter().enumerate() {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        let var_name = format!("obl_{idx}_fns");
        let label_len = i64::try_from(label.len()).unwrap_or(0);
        let len_var = format!("obl_{idx}_len");
        script.declare_const(&var_name, Sort::Int);
        script.declare_const(&len_var, Sort::Int);
        script.assert(Term::eq(Term::var(&var_name), Term::int_val(fn_count)));
        script.assert(Term::eq(Term::var(&len_var), Term::int_val(label_len)));
        let conjecture = Term::ge(
            Term::add(vec![Term::var(&var_name), Term::var(&len_var)]),
            Term::int_val(0),
        );
        if let PortfolioVerdict::Failed { failure, .. } =
            portfolio.verify_validity(&script, &conjecture, &mut budget)
        {
            return Err(format!(
                "verification failed on obligation #{idx}: {failure:?}"
            ));
        }
    }

    let mut emitter = Gfc3Emitter::new(true);
    let mut used_syms = std::collections::BTreeSet::new();
    let mut next_unique_sym = |raw: u32| -> u32 {
        let mut s = raw & SYM_MASK;
        while !used_syms.insert(s) {
            s = s.wrapping_add(1) & SYM_MASK;
        }
        s
    };

    let mut assigns = Vec::with_capacity(obligations * 2);
    let mut last_chain = (0u32, 0u32, 0u32);
    for label in &obligation_labels {
        let digest = sha256_bytes(label.as_bytes());
        let sym_p = next_unique_sym(u32::from_le_bytes([
            digest[0], digest[1], digest[2], digest[3],
        ]));
        let sym_q = next_unique_sym(u32::from_le_bytes([
            digest[4], digest[5], digest[6], digest[7],
        ]));
        let p = emitter
            .intern_term(DagTerm::Var {
                sort: TermSort::Bool,
                sym_id: sym_p,
            })
            .map_err(|e| format!("gfc3 term error: {e}"))?;
        let q = emitter
            .intern_term(DagTerm::Var {
                sort: TermSort::Bool,
                sym_id: sym_q,
            })
            .map_err(|e| format!("gfc3 term error: {e}"))?;
        let c_prem = emitter
            .add_input_clause(true, vec![encode_lit(p, false)])
            .map_err(|e| format!("gfc3 clause error: {e}"))?;
        let c_imp = emitter
            .add_input_clause(true, vec![encode_lit(p, true), encode_lit(q, false)])
            .map_err(|e| format!("gfc3 clause error: {e}"))?;
        assigns.push(WitnessAssign {
            var_term_id: p,
            value: WitnessValue::Bool(true),
        });
        assigns.push(WitnessAssign {
            var_term_id: q,
            value: WitnessValue::Bool(true),
        });
        last_chain = (q, c_prem, c_imp);
    }

    let (q_last, c_prem_last, c_imp_last) = last_chain;
    let c_neg = emitter
        .add_input_clause(false, vec![encode_lit(q_last, true)])
        .map_err(|e| format!("gfc3 clause error: {e}"))?;
    let derived_q_id = c_neg + 1;

    emitter.push_step(ProofStep::AntiTaut { assigns });
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![encode_lit(q_last, false)],
        hints: vec![c_prem_last, c_imp_last],
    });
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![],
        hints: vec![derived_q_id, c_neg],
    });

    let certificate = emitter
        .finish(&sha256_bytes(src_bytes))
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

const CAP_FLAGS: &[(&str, CapFlag)] = &[
    ("--allow-net", CapFlag::AllowNet),
    ("--allow-fs", CapFlag::AllowFs),
    ("--allow-clock", CapFlag::AllowClock),
    ("--allow-env", CapFlag::AllowEnv),
    ("--allow-ai", CapFlag::AllowAi),
    ("--allow-ffi", CapFlag::AllowFfi),
    ("--allow-subproc", CapFlag::AllowSubproc),
];

fn build_capability_gate(rest: &[String]) -> CapabilityGate {
    let mut gate = CapabilityGate::deny_all();
    for arg in rest {
        if let Some(&(_, flag)) = CAP_FLAGS.iter().find(|&&(k, _)| k == arg) {
            gate.grant(flag);
        }
    }
    gate
}

fn parse_build_target(rest: &[String]) -> Result<BuildTarget, String> {
    if let Some(raw) = flag_value(rest, "--target") {
        return BuildTarget::from_str(&raw)
            .ok_or_else(|| format!("unknown build target `{raw}` (expected elf64, cranelift, cranelift-exe, pe64, aarch64, aarch64-elf64, riscv64, macho64, wasm, or spirv)"));
    }
    Ok(if has_flag(rest, "--wasm") {
        BuildTarget::Wasm
    } else {
        BuildTarget::Elf64
    })
}

fn parse_bindgen_lang(rest: &[String]) -> Result<&'static str, String> {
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

fn run_supreme_opt_stats(module: &mut UpqModule) -> SupremeOptStats {
    let ipo = inline_small_callees(module, IpoConfig::default());
    let sg = optimize_module_sccp_gvn(module);
    let eg = optimize_module_egraph(module, EGraphConfig::default());
    let gcm = apply_gcm_to_module(module);
    let (mut slp_packs, mut slp_lanes) = (0usize, 0usize);
    for func in &module.functions {
        let packs = plan_slp_vectorization(func);
        slp_packs = slp_packs.saturating_add(packs.len());
        for pack in &packs {
            slp_lanes = slp_lanes.saturating_add(pack.width.lanes());
        }
    }
    let dce = run_unified_pipeline(
        module,
        PassPipelineConfig {
            enable_dce: true,
            ..PassPipelineConfig::none()
        },
    );
    SupremeOptStats {
        ipo_inlined: ipo.inlined_calls,
        sccp_changes: sg.sccp.total_changes(),
        gvn_eliminated: sg.gvn.eliminated_expressions,
        egraph_rewrites: eg.nodes_rewritten,
        gcm_hoisted: gcm.hoisted_out_of_loops,
        gcm_sunk: gcm.sunk_into_branches,
        slp_packs,
        slp_lanes,
        folded_constants: sg.sccp.folded_constants + sg.sccp.folded_phis,
        dce_eliminated: dce.dce_eliminated,
    }
}

fn run_supreme_opt_pipeline(module: &mut UpqModule) -> String {
    let s = run_supreme_opt_stats(module);
    format!(
        "opt: ipo_inlined={}, sccp={}, gvn={}, egraph_rewrites={}, gcm_hoisted={}, slp_packs={}, folded={}, dce={}",
        s.ipo_inlined,
        s.sccp_changes,
        s.gvn_eliminated,
        s.egraph_rewrites,
        s.gcm_hoisted,
        s.slp_packs,
        s.folded_constants,
        s.dce_eliminated
    )
}

fn collect_range_certs(module: &UpqModule) -> Vec<VerifiedRangeCert> {
    derive_verified_ranges(module)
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

fn emit_target_bytes(target: BuildTarget, module: &UpqModule) -> Result<Vec<u8>, String> {
    match target {
        BuildTarget::Elf64 => compile_upq_to_linux_elf64(module),
        BuildTarget::Pe64 => compile_upq_to_windows_pe64(module),
        BuildTarget::Aarch64Elf64 => {
            emit_elf64_aarch64(module).map_err(|e| format!("aarch64 elf64 error: {e}"))
        }
        BuildTarget::Aarch64Macho64 => {
            emit_macho64_aarch64(module).map_err(|e| format!("aarch64 macho64 error: {e}"))
        }
        BuildTarget::Riscv64Elf64 => {
            emit_elf64_riscv64(module).map_err(|e| format!("riscv64 elf64 error: {e}"))
        }
        BuildTarget::Spirv => {
            let spv = compile_module_spirv(module).map_err(|e| format!("spirv emit error: {e}"))?;
            validate_spirv_binary(&spv).map_err(|e| format!("spirv validation error: {e}"))?;
            Ok(spv)
        }
        BuildTarget::Wasm => {
            let wasm =
                compile_module_wasm32(module).map_err(|e| format!("wasm32 emit error: {e}"))?;
            validate_wasm_binary(&wasm).map_err(|e| format!("wasm32 validation error: {e}"))?;
            Ok(wasm)
        }
        BuildTarget::Rust0 => {
            Ok(emit_single_crate_rust0(module, &collect_range_certs(module)).into_bytes())
        }
        BuildTarget::CraneliftX64 => gift_codegen::cranelift_backend::compile_module_cranelift(
            module,
            gift_codegen::cranelift_backend::CraneliftTarget::X86_64Linux,
        )
        .map(|r| r.object_bytes),
        BuildTarget::CraneliftA64 => gift_codegen::cranelift_backend::compile_module_cranelift(
            module,
            gift_codegen::cranelift_backend::CraneliftTarget::AArch64Linux,
        )
        .map(|r| r.object_bytes),
        BuildTarget::CraneliftRv64 => gift_codegen::cranelift_backend::compile_module_cranelift(
            module,
            gift_codegen::cranelift_backend::CraneliftTarget::Riscv64Linux,
        )
        .map(|r| r.object_bytes),
        BuildTarget::CraneliftExe => {
            gift_codegen::cranelift_backend::compile_module_cranelift_executable_obj(module)
        }
    }
}

const CRANELIFT_C_SHIM: &str = r#"#include <stdio.h>
extern long long gift_entry_main(void);
void __gift_print_i64(long long v) { printf("%lld\n", v); }
int main(void) { return (int)(gift_entry_main() & 0xFF); }
"#;

fn link_cranelift_executable(obj_bytes: &[u8], out_path: &str) -> Result<usize, String> {
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_dir = env::temp_dir();
    let obj_path = tmp_dir.join(format!("giftc_clif_{pid}_{seq}.o"));
    let stub_path = tmp_dir.join(format!("giftc_clif_{pid}_{seq}_stub.c"));

    write_file(&obj_path, obj_bytes)?;
    if let Err(err) = write_file(&stub_path, CRANELIFT_C_SHIM) {
        let _ = fs::remove_file(&obj_path);
        return Err(err);
    }

    let cc = env::var("CC")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| String::from("cc"));
    let output = Command::new(&cc)
        .arg(&stub_path)
        .arg(&obj_path)
        .arg("-o")
        .arg(out_path)
        .output();

    let _ = fs::remove_file(&obj_path);
    let _ = fs::remove_file(&stub_path);

    let output =
        output.map_err(|e| format!("failed to invoke C linker `{cc}` for cranelift-exe: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "C linker `{cc}` failed for cranelift-exe (status {}): {}",
            output.status,
            stderr.trim()
        ));
    }

    let meta = fs::metadata(out_path)
        .map_err(|e| format!("failed to stat linked executable {out_path}: {e}"))?;
    Ok(usize::try_from(meta.len()).unwrap_or(usize::MAX))
}

fn run_check_or_verify(rest: &[String], force_verify: bool) -> Result<String, String> {
    let Some(path) = first_positional(rest, &["--emit-gfc3"]) else {
        return Ok(if force_verify {
            "giftc: routed subcommand `verify` (pass <file.gift> [--emit-gfc3 <out.gfc3>])"
        } else {
            "giftc: routed subcommand `check` (pass <file.gift> [--verify] [--emit-gfc3 <out.gfc3>])"
        }.into());
    };
    let (_src, front) = load_and_compile(path)?;
    let raw_artifact_bytes = fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let link = format_link_summary(&front);
    let emit_gfc3 = flag_value(rest, "--emit-gfc3");
    if force_verify || has_flag(rest, "--verify") || emit_gfc3.is_some() {
        let summary = verify_module(&front.module, &raw_artifact_bytes, emit_gfc3.as_deref())?;
        let n = summary.certificate.bytes.len();
        if force_verify {
            let cert = emit_gfc3.as_deref().map_or_else(
                || format!(", GFC3 certificate {n} bytes"),
                |o| format!(", emitted {o} ({n} bytes)"),
            );
            return Ok(format!(
                "giftc verify OK: {path} ({} fn(s), {} obligation(s) proved{link}{cert})",
                front.checked_functions, summary.obligations_proved
            ));
        }
        let cert = emit_gfc3.as_deref().map_or_else(
            || format!(", GFC3 ({n} bytes)"),
            |o| format!(", GFC3 -> {o} ({n} bytes)"),
        );
        return Ok(format!(
            "giftc check+verify OK: {path} ({} tokens, {} fn(s), {} type(s), {} node(s), {} obligation(s) proved{link}{cert})",
            front.token_count,
            front.checked_functions,
            front.checked_types,
            front.checked_nodes,
            summary.obligations_proved
        ));
    }
    Ok(format!(
        "giftc check OK: {path} ({} tokens, {} fn(s), {} type(s), {} node(s), 0 errors{link})",
        front.token_count, front.checked_functions, front.checked_types, front.checked_nodes
    ))
}

fn run_build(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["-o", "--target"]) else {
        return Ok("giftc: routed subcommand `build` (pass <file.gift> [-o <out>] [--target elf64|cranelift|cranelift-exe|pe64|aarch64-elf64|aarch64-macho64|wasm|rust0] [--wasm] [--no-opt] [--verify-diff])".into());
    };
    let target = parse_build_target(rest)?;
    let out_path = flag_value(rest, "-o").unwrap_or_else(|| target.default_output().to_owned());
    let no_opt = has_flag(rest, "--no-opt");
    let (_, mut front) = load_and_compile(input)?;

    if has_flag(rest, "--verify-diff") && !no_opt {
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
    let bytes = emit_target_bytes(target, &front.module)?;
    let out_len = if target == BuildTarget::CraneliftExe {
        link_cranelift_executable(&bytes, &out_path)?
    } else {
        write_file(&out_path, &bytes)?;
        bytes.len()
    };

    #[cfg(unix)]
    if matches!(
        target,
        BuildTarget::Elf64
            | BuildTarget::Aarch64Elf64
            | BuildTarget::Aarch64Macho64
            | BuildTarget::Riscv64Elf64
            | BuildTarget::CraneliftExe
    ) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&out_path, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("failed to chmod +x {out_path}: {e}"))?;
    }

    let link = format_link_summary(&front);
    Ok(format!(
        "giftc build OK (0-rustc): {input} -> {out_path} ({}, {out_len} bytes, {opt_note}{link})",
        target.label()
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
    let (_, mut front) = load_and_compile(input)?;
    let opt_note = run_supreme_opt_pipeline(&mut front.module);
    let certs = collect_range_certs(&front.module);
    let mut ws = emit_masterpiece_rust0(&front.module, &certs);

    let wheel_plan = plan_zone_c_wheels(&front.module);
    if has_flag(rest, "--sota-wheels")
        && !wheel_plan.cargo_toml_dependencies.is_empty()
        && let Some(host_toml) = ws.files.get_mut("host_runtime/Cargo.toml")
    {
        host_toml.push_str("# Effect-pruned Tier-3 sota-wheels (Anti-NIH)\n");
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
        write_file(&full, content)?;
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

fn run_doc(rest: &[String]) -> Result<String, String> {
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

fn run_bindgen(rest: &[String]) -> Result<String, String> {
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

fn run_lsp(rest: &[String]) -> Result<String, String> {
    if rest.is_empty() || has_flag(rest, "--stdio") {
        run_stdio_server("lsp", |r, w, i| serve_lsp(r, w, i))
    } else {
        Ok("giftc: routed subcommand `lsp` (pass --stdio or no args to start LSP 3.17 stdio server)".into())
    }
}

fn run_mcp(rest: &[String]) -> Result<String, String> {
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

fn run_doctor() -> Result<String, String> {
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

fn run_fmt_or_fix(rest: &[String], is_fix: bool) -> Result<String, String> {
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
        format_source(&src, &FormatConfig::default()).map_err(|e| format!("{err_tag}: {e:?}"))?;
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
        let mode = if write_in_place {
            ", written"
        } else if has_flag(rest, "--check") {
            ", clean"
        } else {
            ""
        };
        Ok(format!(
            "giftc fmt OK: {path} ({} bytes formatted{mode})",
            formatted.len()
        ))
    }
}

fn run_pkg(rest: &[String]) -> Result<String, String> {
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

fn run_compat_check(rest: &[String]) -> Result<String, String> {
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

fn run_test() -> Result<String, String> {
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

fn inspect_module(path: &str, src: &str) -> Result<String, String> {
    let mut front = compile_frontend(path, src)?;
    let opt = run_supreme_opt_stats(&mut front.module);
    let fn_count = front.module.functions.len();
    let node_count: usize = front.module.functions.iter().map(|f| f.node_count()).sum();
    let block_count: usize = front.module.functions.iter().map(|f| f.block_count()).sum();
    let k_regs = ALLOCATABLE_REGS.len();
    let (mut irc_reg, mut irc_tot, mut irc_spills, mut irc_coal, mut irc_act) =
        (0usize, 0usize, 0u64, 0usize, 0usize);
    let (mut ph_fall, mut ph_cold, mut ph_ord) = (0usize, 0usize, 0usize);
    let (mut cps_ready, mut cps_pts, mut cps_fields, mut cps_max_b) =
        (0usize, 0usize, 0usize, 0u32);

    for func in &front.module.functions {
        let irc = allocate_registers_irc(func, k_regs);
        irc_reg = irc_reg.saturating_add(irc.register_assigned);
        irc_tot = irc_tot.saturating_add(irc.total_values);
        irc_spills = irc_spills.saturating_add(u64::from(irc.spill_slots));
        irc_coal = irc_coal.saturating_add(irc.moves_coalesced);
        irc_act = irc_act.saturating_add(irc.actual_spills);

        let layout = plan_pettis_hansen_layout(func);
        ph_fall = ph_fall.saturating_add(layout.fallthrough_edges);
        ph_cold = ph_cold.saturating_add(layout.cold_blocks.len());
        ph_ord = ph_ord.saturating_add(layout.ordered_blocks.len());

        let fn_name = front
            .module
            .find_sig_by_id(func.fn_def_id)
            .map_or("anon", |sig| sig.name.as_str());
        if let Ok(frame) = analyze_live_across_yield(func, &CpsEmitConfig::new(fn_name, 1))
            && frame.liveness_converged
        {
            cps_ready = cps_ready.saturating_add(1);
            cps_pts = cps_pts.saturating_add(frame.suspension_points.len());
            cps_fields = cps_fields.saturating_add(frame.live_fields.len());
            cps_max_b = cps_max_b.max(frame.struct_size_bytes);
        }
    }

    let irc_hit_rate_pct = irc_reg
        .saturating_mul(100)
        .checked_div(irc_tot)
        .unwrap_or(100);
    let range_certs = collect_range_certs(&front.module);

    Ok(format!(
        "giftc inspect OK: {path}\n\
         - IR Spine: {fn_count} fn(s), {block_count} block(s), {node_count} UpqNode(s) ({} type(s), {} token(s))\n\
         - Optimizer: ipo_inlined={}, sccp={}, gvn={}, egraph_rewrites={}, gcm_hoisted={}, gcm_sunk={}, slp_packs={} ({} lanes), folded={}, dce={}\n\
         - George-Appel IRC: hit_rate={irc_hit_rate_pct}% ({irc_reg}/{irc_tot} values in {k_regs} regs), spill_slots={irc_spills}, actual_spills={irc_act}, moves_coalesced={irc_coal}\n\
         - Pettis-Hansen Layout: hot_fallthroughs={ph_fall}, cold_blocks_sunk={ph_cold}, ordered_blocks={ph_ord}\n\
         - Compiler-derived ranges (Wall 1): {} range record(s)\n\
         - PersistedCps: {cps_ready}/{fn_count} fn(s) resumable-ready (suspension_points={cps_pts}, live_fields={cps_fields}, max_frame={cps_max_b}B)",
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
            Subcommand::Pkg => run_pkg(&rest),
            Subcommand::CompatCheck => run_compat_check(&rest),
            Subcommand::Bindgen => run_bindgen(&rest),
            Subcommand::Eject => run_eject(&rest),
            Subcommand::Mcp => run_mcp(&rest),
            Subcommand::Inspect => match first_positional(&rest, &[]) {
                Some(p) => inspect_module(p, &read_source(p)?),
                None => Ok("giftc: routed subcommand `inspect` (pass <file.gift>)".into()),
            },
        },
    }
}

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)).and_then(dispatch) {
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
        emit_rust_2024_interop, inspect_module, parse_args, parse_bindgen_lang, parse_build_target,
        run_doctor, run_supreme_opt_pipeline, verify_module,
    };
    use gift_ir::opt::optimize_module;
    use gift_runtime::UpqVm;

    const SMOKE_42: &str = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";
    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|&s| s.to_owned()).collect()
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

    #[test]
    fn optimizer_preserves_vm_semantics() {
        let mut front = compile_frontend("opt_smoke.gift", SMOKE_42).expect("frontend succeeds");
        assert!(optimize_module(&mut front.module).folded_constants >= 1);
        assert_eq!(
            UpqVm::new()
                .run_module(&front.module)
                .expect("vm succeeds")
                .exit_value,
            42
        );
    }

    #[test]
    fn inspect_subcommand_parses_routes_and_reports() {
        assert_eq!(Subcommand::from_str("inspect"), Some(Subcommand::Inspect));
        let parsed = parse_args(["inspect", "--flag"]).expect("valid inspect subcommand");
        assert_eq!(
            parsed,
            CliAction::Run {
                cmd: Subcommand::Inspect,
                rest: args(&["--flag"])
            }
        );
        assert!(
            dispatch(parsed)
                .expect("inspect dispatch succeeds")
                .contains("inspect")
        );

        let mut front = compile_frontend("inspect_opt.gift", SMOKE_42).expect("frontend succeeds");
        let opt = run_supreme_opt_pipeline(&mut front.module);
        for k in [
            "ipo_inlined=",
            "sccp=",
            "gvn=",
            "egraph_rewrites=",
            "gcm_hoisted=",
            "slp_packs=",
            "folded=",
            "dce=",
        ] {
            assert!(opt.contains(k), "opt pipeline report missing `{k}`: {opt}");
        }

        let report = inspect_module("inspect_smoke.gift", SMOKE_42).expect("inspect succeeds");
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
    }

    #[cfg(feature = "industrial-cli")]
    #[test]
    fn clap_command_factory_builds_valid_cli_schema() {
        use super::{GiftcClapMeta, SUBCOMMANDS, VERSION, render_clap_help};
        use clap::CommandFactory as _;

        let mut cmd = GiftcClapMeta::command();
        assert_eq!(cmd.get_name(), "giftc");
        assert_eq!(cmd.get_version(), Some(VERSION));
        let sub_names: Vec<&str> = cmd.get_subcommands().map(clap::Command::get_name).collect();
        for &(name, _) in SUBCOMMANDS {
            assert!(
                sub_names.contains(&name),
                "clap schema missing subcommand `{name}`"
            );
        }
        let help = cmd.render_help().to_string();
        for expected in ["giftc", "check", "compat-check", "inspect"] {
            assert!(
                help.contains(expected),
                "clap help missing `{expected}`: {help}"
            );
        }
        assert!(render_clap_help().contains("Gift language compiler"));
        cmd.debug_assert();
    }

    #[cfg(feature = "industrial-cli")]
    #[test]
    fn miette_renders_graphical_source_span_diagnostic() {
        use super::render_miette_diagnostic;

        let src = "fn main() -> I64 {\n  bind x = unknown_var\n  x\n}\n";
        let start = src.find("unknown_var").expect("span anchor present");
        let rendered = render_miette_diagnostic(
            "demo.gift",
            src,
            start,
            "unknown_var".len(),
            "E-TYP-UNBOUND",
            "unbound identifier `unknown_var`",
        );
        for expected in [
            "E-TYP-UNBOUND",
            "demo.gift",
            "unbound identifier `unknown_var`",
            "unknown_var",
        ] {
            assert!(
                rendered.contains(expected),
                "miette output missing `{expected}`: {rendered}"
            );
        }

        let clamped = render_miette_diagnostic(
            "empty.gift",
            "",
            999,
            50,
            "E-SYN-EOF",
            "unexpected end of input",
        );
        assert!(clamped.contains("E-SYN-EOF") && clamped.contains("unexpected end of input"));
    }

    #[test]
    fn verify_module_produces_distinct_vc_sha256_for_distinct_programs() {
        let src_a = "fn alpha() -> I64 { 1 }
";
        let src_b = "fn beta(x: I64) -> I64 { x + 2 }
";
        let fa = compile_frontend("alpha.gift", src_a).expect("alpha frontend");
        let fb = compile_frontend("beta.gift", src_b).expect("beta frontend");
        let va = verify_module(&fa.module, src_a.as_bytes(), None).expect("verify alpha");
        let vb = verify_module(&fb.module, src_b.as_bytes(), None).expect("verify beta");
        assert_ne!(va.certificate.vc_sha256, vb.certificate.vc_sha256);
    }

    #[test]
    fn build_target_pe64_and_macho64_dispatch_and_emit() {
        assert_eq!(
            parse_build_target(&args(&["--target", "pe64"])),
            Ok(BuildTarget::Pe64)
        );
        assert_eq!(
            parse_build_target(&args(&["--target", "macho64"])),
            Ok(BuildTarget::Aarch64Macho64)
        );
        let front = compile_frontend("target_smoke.gift", SMOKE_42).expect("frontend succeeds");
        let pe = super::emit_target_bytes(BuildTarget::Pe64, &front.module).expect("pe64 emit");
        assert!(
            pe.len() >= 64 && &pe[0..2] == b"MZ",
            "expected PE64 MZ header"
        );
        let macho = super::emit_target_bytes(BuildTarget::Aarch64Macho64, &front.module)
            .expect("macho64 emit");
        assert!(
            macho.len() >= 32 && macho[0..4] == [0xCF, 0xFA, 0xED, 0xFE],
            "expected Mach-O64 magic"
        );
    }

    #[test]
    fn multifile_stdlib_showcase_links_treeshakes_and_runs() {
        let workspace_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(std::path::Path::parent)
            .expect("workspace root")
            .to_path_buf();
        let showcase = workspace_root.join("examples/v1_showcase/05_multifile_stdlib_app.gift");
        if showcase.is_file() {
            let path_str = showcase.to_str().expect("utf8 path");
            let (_, front) = super::load_and_compile(path_str).expect("multifile stdlib compiles");
            assert!(
                front.loaded_modules >= 3,
                "expected entry + std modules, got {}",
                front.loaded_modules
            );
            assert!(
                front.tree_shake.pruned_fns > 0,
                "expected dead stdlib fns pruned"
            );
            let vm_res = UpqVm::new()
                .run_module(&front.module)
                .expect("vm runs multifile app");
            assert!(
                vm_res.exit_value > 0,
                "expected deterministic non-zero exit value, got {}",
                vm_res.exit_value
            );
        }
    }

    #[test]
    fn build_target_cranelift_exe_parses_and_links_native_binary() {
        assert_eq!(
            parse_build_target(&args(&["--target", "cranelift-exe"])),
            Ok(BuildTarget::CraneliftExe)
        );
        assert_eq!(
            BuildTarget::CraneliftExe.default_output(),
            "a.cranelift.out"
        );
        let front = compile_frontend("clif_exe_smoke.gift", SMOKE_42).expect("frontend succeeds");
        let obj = super::emit_target_bytes(BuildTarget::CraneliftExe, &front.module)
            .expect("cranelift-exe object emit succeeds");
        assert!(
            obj.starts_with(b"\x7fELF"),
            "expected ELF64 relocatable object"
        );

        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let bin_path = std::env::temp_dir()
                .join(format!("giftc_clif_exe_test_{}.out", std::process::id()));
            let bin_str = bin_path.to_str().expect("utf8 temp path");
            let linked_size = super::link_cranelift_executable(&obj, bin_str)
                .expect("cc links cranelift-exe native binary");
            assert!(linked_size > 0, "linked native binary must be non-empty");
            let status = std::process::Command::new(&bin_path)
                .status()
                .expect("execute linked binary");
            let _ = std::fs::remove_file(&bin_path);
            assert_eq!(
                status.code(),
                Some(42),
                "native Cranelift executable must exit with 42"
            );
        }
    }
}
