//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Interactive REPL (`giftc repl`) entrypoint and zero-dependency stdio runner.

pub mod completeness;
pub mod session;

#[cfg(test)]
mod tests;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

pub use completeness::{InputCompleteness, check_input_completeness};
pub use session::{DEFAULT_REPL_FUEL, DEFAULT_REPL_SEED, ReplOutput, ReplSession};

const ERR_E_REPL_CLI_ARG: &str = "E-REPL-CLI-ARG";
const ERR_E_REPL_IO_CODE: &str = "E-REPL-IO";
const ERR_E_REPL_VM_CODE: &str = "E-REPL-VM";

const EXIT_OK: u8 = 0;
const EXIT_RUNTIME_FAILURE: u8 = 1;
const EXIT_DIAGNOSTIC_ERROR: u8 = 2;
const EXIT_CLI_OR_IO_ERROR: u8 = 3;

/// Configuration options for [`run_repl_io`] and [`cmd_repl`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplOptions {
    /// Deterministic VM fuel budget per cell.
    pub fuel_budget: u64,
    /// Deterministic PRNG seed for the session.
    pub rng_seed: u64,
    /// Optional `.gift` file loaded atomically before entering the prompt loop.
    pub load_file: Option<PathBuf>,
    /// Optional single cell/expression evaluated non-interactively (`--eval <expr>`).
    pub eval_expr: Option<String>,
    /// When `true`, suppresses interactive banner/prompts for clean piped/CI runs.
    pub batch: bool,
}

impl Default for ReplOptions {
    fn default() -> Self {
        Self {
            fuel_budget: DEFAULT_REPL_FUEL,
            rng_seed: DEFAULT_REPL_SEED,
            load_file: None,
            eval_expr: None,
            batch: false,
        }
    }
}

/// Executes the interactive REPL loop (or `--eval` single-shot evaluation) over
/// arbitrary `BufRead` / `Write` streams (zero TTY requirement, deterministic for
/// piped and in-memory `Cursor` tests).
pub fn run_repl_io<R: BufRead, W: Write>(reader: R, writer: &mut W, opts: ReplOptions) -> ExitCode {
    let mut session = ReplSession::with_config(opts.fuel_budget, opts.rng_seed);

    if !opts.batch && opts.eval_expr.is_none() {
        let _ = writeln!(
            writer,
            "Gift 0.1.0 REPL (fuel={}, seed=0x{:016x}) — type :help for commands, :quit to exit",
            session.fuel_budget(),
            session.rng_seed()
        );
    }

    if let Some(ref path) = opts.load_file {
        let load_cmd = format!(":load {}", path.display());
        match session.eval_input(&load_cmd) {
            ReplOutput::Info(msg) | ReplOutput::Value(msg) => {
                if opts.eval_expr.is_none() && !msg.is_empty() {
                    let _ = writeln!(writer, "{msg}");
                }
            }
            ReplOutput::Diagnostics(diags) => {
                for d in &diags {
                    let _ = writeln!(writer, "error: {d}");
                }
                return classify_diagnostics_exit_code(&diags);
            }
            ReplOutput::Exit => return ExitCode::from(EXIT_OK),
        }
    }

    if let Some(ref expr) = opts.eval_expr {
        return eval_single_expr(&mut session, writer, expr);
    }

    let mut buffer = String::new();
    let mut lines = reader.lines();

    loop {
        if !opts.batch {
            if buffer.is_empty() {
                let _ = write!(writer, "gift[{}]> ", session.cell_seq().saturating_add(1));
            } else {
                let _ = write!(writer, "    .. ");
            }
            let _ = writer.flush();
        }

        let next_line = match lines.next() {
            Some(Ok(line)) => line,
            Some(Err(e)) => {
                let _ = writeln!(writer, "error: {ERR_E_REPL_IO_CODE}: I/O read failure: {e}");
                return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
            }
            None => {
                if !buffer.trim().is_empty() {
                    let out = session.eval_input(&buffer);
                    let _ = write_repl_output(writer, &out);
                }
                break;
            }
        };

        if !buffer.is_empty() {
            buffer.push('\n');
        }
        buffer.push_str(&next_line);

        if check_input_completeness(&buffer) == InputCompleteness::Incomplete {
            continue;
        }

        let output = session.eval_input(&buffer);
        buffer.clear();

        if write_repl_output(writer, &output) {
            break;
        }
    }

    ExitCode::from(EXIT_OK)
}

fn eval_single_expr<W: Write>(session: &mut ReplSession, writer: &mut W, expr: &str) -> ExitCode {
    if expr.trim().is_empty() {
        let _ = writeln!(
            writer,
            "error: {ERR_E_REPL_CLI_ARG}: `--eval` requires a non-empty expression"
        );
        return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
    }

    match session.eval_input(expr) {
        ReplOutput::Value(msg) | ReplOutput::Info(msg) => {
            if !msg.is_empty() && writeln!(writer, "{msg}").is_err() {
                return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
            }
            ExitCode::from(EXIT_OK)
        }
        ReplOutput::Exit => ExitCode::from(EXIT_OK),
        ReplOutput::Diagnostics(diags) => {
            for d in &diags {
                if writeln!(writer, "error: {d}").is_err() {
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                }
            }
            classify_diagnostics_exit_code(&diags)
        }
    }
}

/// Classifies REPL diagnostics into strict process exit codes:
/// - `3`: CLI argument or I/O failure
/// - `1`: VM runtime trap or assertion/invariant failure
/// - `2`: Lexer, syntax, type, or static verification diagnostic error
fn classify_diagnostics_exit_code(diags: &[String]) -> ExitCode {
    if diags.iter().any(|d| {
        d.contains(ERR_E_REPL_IO_CODE)
            || d.contains(ERR_E_REPL_CLI_ARG)
            || d.contains("I/O read failure")
    }) {
        return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
    }

    if diags.iter().any(|d| {
        d.contains(ERR_E_REPL_VM_CODE)
            || d.contains("E-VM-")
            || d.contains("E-ASSERT")
            || d.contains("INVARIANT-VIOLATED")
            || d.contains("OutOfFuel")
            || d.contains("DivisionByZero")
            || d.contains("ArithmeticOverflow")
            || d.contains("TypeTrap")
            || d.contains("did not halt cleanly")
            || d.contains("assertion failed")
    }) {
        return ExitCode::from(EXIT_RUNTIME_FAILURE);
    }

    ExitCode::from(EXIT_DIAGNOSTIC_ERROR)
}

/// Returns `true` iff the REPL loop should terminate (`ReplOutput::Exit`).
fn write_repl_output<W: Write>(writer: &mut W, output: &ReplOutput) -> bool {
    match output {
        ReplOutput::Value(val) | ReplOutput::Info(val) => {
            if !val.is_empty() {
                let _ = writeln!(writer, "{val}");
            }
            false
        }
        ReplOutput::Diagnostics(diags) => {
            for d in diags {
                let _ = writeln!(writer, "error: {d}");
            }
            false
        }
        ReplOutput::Exit => true,
    }
}

/// CLI entrypoint for `giftc repl [--fuel <N>] [--seed <S>] [--load <file.gift>] [--eval <expr>] [--batch]`.
pub fn cmd_repl(args: &[String]) -> ExitCode {
    let mut opts = ReplOptions::default();
    let mut iter = args.iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                let _ = writeln!(
                    io::stdout(),
                    "USAGE: giftc repl [--fuel <N>] [--seed <S>] [--load <file.gift>] [--eval <expr>] [--batch]"
                );
                return ExitCode::from(EXIT_OK);
            }
            "--batch" => opts.batch = true,
            "--fuel" => {
                let Some(val) = iter.next() else {
                    let _ = writeln!(
                        io::stderr(),
                        "{ERR_E_REPL_CLI_ARG}: `--fuel` requires a positive integer"
                    );
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                };
                match val.parse::<u64>() {
                    Ok(n) if n >= 1 => opts.fuel_budget = n,
                    _ => {
                        let _ = writeln!(
                            io::stderr(),
                            "{ERR_E_REPL_CLI_ARG}: invalid `--fuel` value `{val}`"
                        );
                        return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                    }
                }
            }
            "--seed" => {
                let Some(val) = iter.next() else {
                    let _ = writeln!(
                        io::stderr(),
                        "{ERR_E_REPL_CLI_ARG}: `--seed` requires a u64"
                    );
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                };
                let parsed =
                    if let Some(hex) = val.strip_prefix("0x").or_else(|| val.strip_prefix("0X")) {
                        u64::from_str_radix(hex, 16)
                    } else {
                        val.parse::<u64>()
                    };
                match parsed {
                    Ok(s) => opts.rng_seed = s,
                    Err(_) => {
                        let _ = writeln!(
                            io::stderr(),
                            "{ERR_E_REPL_CLI_ARG}: invalid `--seed` value `{val}`"
                        );
                        return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                    }
                }
            }
            "--load" => {
                let Some(val) = iter.next() else {
                    let _ = writeln!(
                        io::stderr(),
                        "{ERR_E_REPL_CLI_ARG}: `--load` requires a file path"
                    );
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                };
                opts.load_file = Some(PathBuf::from(val));
            }
            "--eval" => {
                let Some(val) = iter.next() else {
                    let _ = writeln!(
                        io::stderr(),
                        "{ERR_E_REPL_CLI_ARG}: `--eval` requires an expression"
                    );
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                };
                if val.trim().is_empty() {
                    let _ = writeln!(
                        io::stderr(),
                        "{ERR_E_REPL_CLI_ARG}: `--eval` requires a non-empty expression"
                    );
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                }
                opts.eval_expr = Some(val.clone());
            }
            other if other.starts_with("--eval=") => {
                let val = other.strip_prefix("--eval=").unwrap_or("");
                if val.trim().is_empty() {
                    let _ = writeln!(
                        io::stderr(),
                        "{ERR_E_REPL_CLI_ARG}: `--eval` requires a non-empty expression"
                    );
                    return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
                }
                opts.eval_expr = Some(val.to_owned());
            }
            other => {
                let _ = writeln!(
                    io::stderr(),
                    "{ERR_E_REPL_CLI_ARG}: unknown flag `{other}` (use `--help`)"
                );
                return ExitCode::from(EXIT_CLI_OR_IO_ERROR);
            }
        }
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out_lock = stdout.lock();
    run_repl_io(stdin.lock(), &mut out_lock, opts)
}
