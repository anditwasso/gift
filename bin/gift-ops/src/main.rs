#![forbid(unsafe_code)]

use std::env;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_TEXT: &str = "\
gift-ops - Gift operations, supply-chain, and resilience CLI

USAGE:
    gift-ops <COMMAND> [ARGS...]
    gift-ops --help | -h
    gift-ops --version | -V

COMMANDS:
    pkg        Manage workspace packages, vendoring, and lockfiles
    sysroot    Build, inspect, or prune offline ABI-keyed sysroots
    ddc        Run Diverse Double-Compiling reproducibility checks
    publish    Package and publish verified releases
    pitr       Manage point-in-time recovery snapshots and replays
    chaos      Execute deterministic fault-injection chaos scenarios
    telemetry  Inspect or export structured observability telemetry
    sbom       Generate SPDX/CycloneDX software bills of materials
    calibrate  Calibrate runtime cost and latency budgets
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpsCommand {
    Pkg,
    Sysroot,
    Ddc,
    Publish,
    Pitr,
    Chaos,
    Telemetry,
    Sbom,
    Calibrate,
}

impl OpsCommand {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "pkg" => Some(Self::Pkg),
            "sysroot" => Some(Self::Sysroot),
            "ddc" => Some(Self::Ddc),
            "publish" => Some(Self::Publish),
            "pitr" => Some(Self::Pitr),
            "chaos" => Some(Self::Chaos),
            "telemetry" => Some(Self::Telemetry),
            "sbom" => Some(Self::Sbom),
            "calibrate" => Some(Self::Calibrate),
            _ => None,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Pkg => "pkg",
            Self::Sysroot => "sysroot",
            Self::Ddc => "ddc",
            Self::Publish => "publish",
            Self::Pitr => "pitr",
            Self::Chaos => "chaos",
            Self::Telemetry => "telemetry",
            Self::Sbom => "sbom",
            Self::Calibrate => "calibrate",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Run { cmd: OpsCommand, rest: Vec<String> },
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
            let cmd = OpsCommand::from_str(other)
                .ok_or_else(|| format!("unknown gift-ops subcommand: {other}"))?;
            let rest: Vec<String> = iter.collect();
            Ok(CliAction::Run { cmd, rest })
        }
    }
}

fn dispatch(action: CliAction) -> Result<String, String> {
    match action {
        CliAction::Help => Ok(HELP_TEXT.to_owned()),
        CliAction::Version => Ok(format!("gift-ops {VERSION}")),
        CliAction::Run { cmd, rest } => Ok(format!(
            "gift-ops: routed subcommand `{}` (args: {})",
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
    use super::{CliAction, OpsCommand, dispatch, parse_args};

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(Vec::<String>::new()), Ok(CliAction::Help));
        assert_eq!(parse_args(["--help"]), Ok(CliAction::Help));
        assert_eq!(parse_args(["-V"]), Ok(CliAction::Version));
    }

    #[test]
    fn routes_all_nine_ops_subcommands() {
        let cases = [
            ("pkg", OpsCommand::Pkg),
            ("sysroot", OpsCommand::Sysroot),
            ("ddc", OpsCommand::Ddc),
            ("publish", OpsCommand::Publish),
            ("pitr", OpsCommand::Pitr),
            ("chaos", OpsCommand::Chaos),
            ("telemetry", OpsCommand::Telemetry),
            ("sbom", OpsCommand::Sbom),
            ("calibrate", OpsCommand::Calibrate),
        ];
        assert_eq!(cases.len(), 9);
        for (name, expected) in cases {
            let parsed = parse_args([name, "--dry-run"]).expect("valid ops subcommand");
            assert_eq!(
                parsed,
                CliAction::Run {
                    cmd: expected,
                    rest: vec!["--dry-run".to_owned()],
                }
            );
            let output = dispatch(parsed).expect("dispatch succeeds");
            assert!(output.contains(name));
        }
    }

    #[test]
    fn rejects_unknown_ops_subcommand() {
        let err = parse_args(["unknown-op"]).expect_err("should fail");
        assert!(err.contains("unknown gift-ops subcommand"));
    }
}
