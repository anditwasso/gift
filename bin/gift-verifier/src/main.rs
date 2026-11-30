#![forbid(unsafe_code)]

use std::env;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    SrcZa,
    MemIr,
    MachDomain,
    VerdictMux,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Help,
    Version,
    Verify { gate: Gate, target: String },
}

fn parse_gate(raw: &str) -> Result<Gate, String> {
    match raw {
        "1" | "src-za" => Ok(Gate::SrcZa),
        "2" | "memir" => Ok(Gate::MemIr),
        "3" | "mach" => Ok(Gate::MachDomain),
        "4" | "verdict" => Ok(Gate::VerdictMux),
        "all" => Ok(Gate::All),
        _ => Err(format!("invalid gate selector: {raw}")),
    }
}

fn parse_args<I, S>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut gate = Gate::All;
    let mut target: Option<String> = None;
    let mut iter = args.into_iter().map(Into::into);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--version" | "-V" => return Ok(Action::Version),
            "--gate" => {
                let val = iter.next().ok_or_else(|| "missing value for --gate".to_owned())?;
                gate = parse_gate(&val)?;
            }
            "--input" => {
                let val = iter.next().ok_or_else(|| "missing value for --input".to_owned())?;
                target = Some(val);
            }
            s if s.starts_with('-') => return Err(format!("unknown flag: {s}")),
            pos => {
                if target.is_some() {
                    return Err(format!("unexpected extra argument: {pos}"));
                }
                target = Some(pos.to_owned());
            }
        }
    }
    match target {
        Some(path) => Ok(Action::Verify { gate, target: path }),
        None => Ok(Action::Help),
    }
}

fn run_gate(gate: Gate, target: &str) -> String {
    let stages: &[&str] = match gate {
        Gate::SrcZa => &["gate1:src-za"],
        Gate::MemIr => &["gate2:memir+epoch-lens"],
        Gate::MachDomain => &["gate3:mach+hw-domain"],
        Gate::VerdictMux => &["gate4:verdict-mux"],
        Gate::All => &[
            "gate1:src-za",
            "gate2:memir+epoch-lens",
            "gate3:mach+hw-domain",
            "gate4:verdict-mux",
        ],
    };
    format!("gift-verifier: target={target} stages={}", stages.join(","))
}

fn dispatch(action: Action) -> String {
    match action {
        Action::Help => {
            "gift-verifier [--gate 1|2|3|4|all] [--input <path> | <path>] [--version]".to_owned()
        }
        Action::Version => format!("gift-verifier {VERSION}"),
        Action::Verify { gate, target } => run_gate(gate, &target),
    }
}

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)) {
        Ok(action) => {
            println!("{}", dispatch(action));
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
    use super::{Action, Gate, dispatch, parse_args};

    #[test]
    fn parses_flags_and_four_gates() {
        assert_eq!(parse_args(Vec::<String>::new()), Ok(Action::Help));
        assert_eq!(parse_args(["--version"]), Ok(Action::Version));
        let all = parse_args(["bundle.gfc"]).expect("default all gates");
        assert!(dispatch(all).contains("gate4:verdict-mux"));
        for (flag, expected) in [
            ("1", Gate::SrcZa),
            ("2", Gate::MemIr),
            ("3", Gate::MachDomain),
            ("4", Gate::VerdictMux),
            ("all", Gate::All),
        ] {
            let act = parse_args(["--gate", flag, "--input", "a.gfc"]).expect("valid gate");
            assert_eq!(act, Action::Verify { gate: expected, target: "a.gfc".to_owned() });
        }
    }

    #[test]
    fn rejects_bad_gate_and_unknown_flag() {
        assert!(parse_args(["--gate", "9", "a.gfc"]).is_err());
        assert!(parse_args(["--bogus"]).is_err());
    }
}
