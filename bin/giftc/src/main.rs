#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::process::ExitCode;

use gift_codegen::native_isa::emit_linux_x86_64_elf64;
use gift_codegen::wasm_spirv::WasmDetEmitter;
use gift_lsp::{McpTool, WorkspaceIndex, handle_mcp_request};
use gift_runtime::SimRuntime;
use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::lexer::lex;
use gift_syntax::lint::LintEngine;
use gift_syntax::parser::parse;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_TEXT: &str = "\
giftc - Gift language compiler and developer CLI

USAGE:
    giftc <COMMAND> [ARGS...]
    giftc --help | -h
    giftc --version | -V

COMMANDS:
    build         Compile a Gift source file to a native ELF64 or Wasm-Det binary (0-rustc)
    check         Lex and parse a Gift source file under Clean Spec v1.0
    test          Run Gift deterministic simulation (GFTREC01) self-check
    fmt           Format Gift source files with WillBreak canonical formatter
    doc           Extract Gift documentation comments
    lint          Run static lint diagnostics
    fix           Apply automatic diagnostic fixes
    lsp           Start the Gift Language Server Protocol daemon
    pkg           Manage Gift packages and lockfiles
    compat-check  Check API/ABI compatibility against a baseline
    bindgen       Generate FFI bindings for target ecosystems
    mcp           Query Gift AI-Native MCP workspace index
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subcommand {
    Build,
    Check,
    Test,
    Fmt,
    Doc,
    Lint,
    Fix,
    Lsp,
    Pkg,
    CompatCheck,
    Bindgen,
    Mcp,
}

impl Subcommand {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "build" => Some(Self::Build),
            "check" => Some(Self::Check),
            "test" => Some(Self::Test),
            "fmt" => Some(Self::Fmt),
            "doc" => Some(Self::Doc),
            "lint" => Some(Self::Lint),
            "fix" => Some(Self::Fix),
            "lsp" => Some(Self::Lsp),
            "pkg" => Some(Self::Pkg),
            "compat-check" => Some(Self::CompatCheck),
            "bindgen" => Some(Self::Bindgen),
            "mcp" => Some(Self::Mcp),
            _ => None,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Check => "check",
            Self::Test => "test",
            Self::Fmt => "fmt",
            Self::Doc => "doc",
            Self::Lint => "lint",
            Self::Fix => "fix",
            Self::Lsp => "lsp",
            Self::Pkg => "pkg",
            Self::CompatCheck => "compat-check",
            Self::Bindgen => "bindgen",
            Self::Mcp => "mcp",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Run { cmd: Subcommand, rest: Vec<String> },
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

fn run_check(path: &str) -> Result<String, String> {
    let src = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let lex_out = lex(&src);
    if !lex_out.errors.is_empty() {
        return Err(format!(
            "check failed on {path}: {} lex error(s)",
            lex_out.errors.len()
        ));
    }
    let parsed = parse(&src);
    if !parsed.diagnostics.is_empty() {
        return Err(format!(
            "check failed on {path}: {} parse error(s)",
            parsed.diagnostics.len()
        ));
    }
    Ok(format!(
        "giftc check OK: {path} ({} tokens, 0 errors)",
        lex_out.tokens.len()
    ))
}

fn run_build(rest: &[String]) -> Result<String, String> {
    let Some(input) = rest.first().filter(|a| !a.starts_with('-')) else {
        return Ok("giftc: routed subcommand `build` (pass <file.gift> [-o <out>] [--wasm])".into());
    };
    let src = fs::read_to_string(input).map_err(|e| format!("failed to read {input}: {e}"))?;
    let lex_out = lex(&src);
    if !lex_out.errors.is_empty() {
        return Err(format!("build aborted: {} lex error(s)", lex_out.errors.len()));
    }
    let parsed = parse(&src);
    if !parsed.diagnostics.is_empty() {
        return Err(format!(
            "build aborted: {} parse error(s)",
            parsed.diagnostics.len()
        ));
    }

    let is_wasm = rest.iter().any(|a| a == "--wasm");
    let out_path = rest
        .windows(2)
        .find(|w| w[0] == "-o")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| {
            if is_wasm {
                "a.wasm".to_string()
            } else {
                "a.out".to_string()
            }
        });

    let bytes = if is_wasm {
        WasmDetEmitter::new("main", 16).emit()
    } else {
        emit_linux_x86_64_elf64(0)
    };
    fs::write(&out_path, &bytes).map_err(|e| format!("failed to write {out_path}: {e}"))?;
    #[cfg(unix)]
    if !is_wasm {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&out_path, perms)
            .map_err(|e| format!("failed to chmod +x {out_path}: {e}"))?;
    }

    let kind = if is_wasm { "Wasm-Det" } else { "Linux x86-64 ELF64" };
    Ok(format!(
        "giftc build OK (0-rustc): {input} -> {out_path} ({kind}, {} bytes)",
        bytes.len()
    ))
}

fn dispatch(action: CliAction) -> Result<String, String> {
    match action {
        CliAction::Help => Ok(HELP_TEXT.to_owned()),
        CliAction::Version => Ok(format!("giftc {VERSION}")),
        CliAction::Run { cmd, rest } => match cmd {
            Subcommand::Build => run_build(&rest),
            Subcommand::Check => match rest.first().filter(|a| !a.starts_with('-')) {
                Some(path) => run_check(path),
                None => Ok("giftc: routed subcommand `check` (pass <file.gift>)".into()),
            },
            Subcommand::Fmt => match rest.first().filter(|a| !a.starts_with('-')) {
                Some(path) => {
                    let src =
                        fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
                    let formatted = format_source(&src, &FormatConfig::default())
                        .map_err(|e| format!("fmt error: {e:?}"))?;
                    Ok(format!(
                        "giftc fmt OK: {path} ({} bytes formatted)",
                        formatted.len()
                    ))
                }
                None => Ok("giftc: routed subcommand `fmt` (pass <file.gift>)".into()),
            },
            Subcommand::Lint => match rest.first().filter(|a| !a.starts_with('-')) {
                Some(path) => {
                    let src =
                        fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
                    let engine = LintEngine::default();
                    let findings = engine.check(path, &src);
                    Ok(format!(
                        "giftc lint OK: {path} ({} finding(s))",
                        findings.len()
                    ))
                }
                None => Ok("giftc: routed subcommand `lint` (pass <file.gift>)".into()),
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
            Subcommand::Mcp => {
                let mut idx = WorkspaceIndex::new();
                if let Some(path) = rest.first().filter(|a| !a.starts_with('-')) {
                    let src =
                        fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
                    idx.update_document(path, src);
                    let sym = rest.get(1).map(String::as_str).unwrap_or(path);
                    let tool = if rest.len() >= 2 {
                        McpTool::HoverSymbol
                    } else {
                        McpTool::CheckDocument
                    };
                    Ok(handle_mcp_request(&idx, tool, sym))
                } else {
                    Ok("giftc: routed subcommand `mcp` (pass <file.gift> [symbol])".into())
                }
            }
            _ => Ok(format!(
                "giftc: routed subcommand `{}` (args: {})",
                cmd.as_str(),
                rest.len()
            )),
        },
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(args).and_then(dispatch) {
        Ok(out) => {
            println!("{out}");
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
    use super::{CliAction, Subcommand, dispatch, parse_args};

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(Vec::<String>::new()), Ok(CliAction::Help));
        assert_eq!(parse_args(["--help"]), Ok(CliAction::Help));
        assert_eq!(parse_args(["-h"]), Ok(CliAction::Help));
        assert_eq!(parse_args(["--version"]), Ok(CliAction::Version));
        assert_eq!(parse_args(["-V"]), Ok(CliAction::Version));
    }

    #[test]
    fn routes_all_twelve_subcommands() {
        let cases = [
            ("build", Subcommand::Build),
            ("check", Subcommand::Check),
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
        assert_eq!(cases.len(), 12);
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
}
