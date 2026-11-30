#![forbid(unsafe_code)]

use std::env;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_TEXT: &str = "\
giftc - Gift language compiler and developer CLI

USAGE:
    giftc <COMMAND> [ARGS...]
    giftc --help | -h
    giftc --version | -V

COMMANDS:
    build         Compile a Gift package or source file
    check         Parse, type-check, and verify without codegen
    test          Run Gift unit and deterministic simulation tests
    fmt           Format Gift source files
    doc           Generate documentation for a Gift package
    lint          Run static lint diagnostics
    fix           Apply automatic diagnostic fixes
    lsp           Start the Gift Language Server Protocol daemon
    pkg           Manage Gift packages and lockfiles
    compat-check  Check API/ABI compatibility against a baseline
    bindgen       Generate FFI bindings for target ecosystems
    mcp           Start the Gift Model Context Protocol server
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

fn dispatch(action: CliAction) -> Result<String, String> {
    match action {
        CliAction::Help => Ok(HELP_TEXT.to_owned()),
        CliAction::Version => Ok(format!("giftc {VERSION}")),
        CliAction::Run { cmd, rest } => Ok(format!(
            "giftc: routed subcommand `{}` (args: {})",
            cmd.as_str(),
            rest.len()
        )),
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
            assert!(output.contains(name));
        }
    }

    #[test]
    fn rejects_unknown_subcommand() {
        let err = parse_args(["not-a-command"]).expect_err("should fail");
        assert!(err.contains("unknown giftc subcommand"));
    }
}
