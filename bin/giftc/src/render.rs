// SPDX-License-Identifier: MPL-2.0
//! Help, miette rich diagnostic, compact diagnostic, and link-summary renderers for `giftc`.

#![forbid(unsafe_code)]

use gift_ir::diag::{DiagSeverity, Diagnostic};
use std::borrow::Cow;

use crate::FrontendOutput;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) fn escape_terminal_controls(text: &str) -> Cow<'_, str> {
    if !text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Cow::Borrowed(text);
    }

    let mut escaped = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\t' => escaped.push(ch),
            _ if ch.is_control() => escaped.extend(ch.escape_debug()),
            _ => escaped.push(ch),
        }
    }
    Cow::Owned(escaped)
}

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
    debug         Start the Gift Debug Adapter Protocol server (`--dap [--program <path>] | --self-test`)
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
pub(crate) struct GiftcClapMeta {
    #[command(subcommand)]
    pub(crate) command: Option<GiftcClapSubcommand>,
}

#[cfg(feature = "industrial-cli")]
#[allow(dead_code)]
#[derive(Debug, clap::Subcommand)]
pub(crate) enum GiftcClapSubcommand {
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
    /// Start the Gift Debug Adapter Protocol server (`--dap [--program <path>] | --self-test`)
    Debug {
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
pub(crate) fn render_clap_help() -> String {
    use clap::CommandFactory as _;
    let mut cmd = GiftcClapMeta::command();
    cmd.render_help().to_string()
}

pub(crate) fn render_help() -> String {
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
pub(crate) fn render_miette_diagnostic(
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

pub(crate) fn format_link_summary(front: &FrontendOutput) -> String {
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

pub(crate) fn format_diagnostics(path: &str, src: &str, diags: &[Diagnostic]) -> String {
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
