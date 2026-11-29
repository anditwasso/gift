//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! World-standard DAP 1.68 + deterministic `GFTREC01` time-travel debugger
//! entrypoint (`giftc debug`).

pub mod dap_protocol;
pub mod dap_server;
pub mod native_dap_proxy;
#[cfg(test)]
mod tests;

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use gift_runtime_ledger::gftrec01_replay::{GftRec01Trace, TimeTravelReplayer};
use serde_json::json;

use crate::cli_envelope::GiftExitCode;
use dap_server::{DapServer, VmDebugSession, run_dap_stdio_loop};

const ERR_DEBUG_ARGS: &str = "E-DEBUG-ARGS";
const ERR_DEBUG_IO: &str = "E-DEBUG-IO";
const ERR_DEBUG_REPLAY: &str = "E-DEBUG-REPLAY";
const ERR_DEBUG_DAP: &str = "E-DEBUG-DAP";

const DEBUG_HELP: &str = "\
Usage: giftc debug [OPTIONS] [<file.gift>]

OPTIONS:
    --dap                            Run Microsoft DAP 1.68 Content-Length stdio server
    --replay <trace.gftrec01.json>   Launch deterministic GFTREC01 time-travel replay session
    -h, --help                       Print debug usage and exit";

/// Execution mode selected for `giftc debug`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugMode {
    /// Live deterministic `.gift` VM stepping session.
    LiveVm(PathBuf),
    /// Bit-exact `GFTREC01` flight-recorder time-travel replay session.
    TimeTravelReplay(PathBuf),
}

/// Parsed CLI options for `giftc debug`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugCliOptions {
    pub mode: Option<DebugMode>,
    pub dap_stdio: bool,
}

/// Parses CLI arguments for `giftc debug`.
///
/// Returns `Ok(None)` when `-h` / `--help` was requested.
///
/// # Errors
/// Returns a structured error message on unknown flags or missing required values.
pub fn parse_debug_args(args: &[String]) -> Result<Option<DebugCliOptions>, String> {
    let mut dap_stdio = false;
    let mut replay_path: Option<PathBuf> = None;
    let mut file_path: Option<PathBuf> = None;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--dap" => dap_stdio = true,
            "--replay" => {
                let Some(next) = iter.next() else {
                    return Err(format!(
                        "{}: `--replay` requires a <trace.gftrec01.json> path",
                        ERR_DEBUG_ARGS
                    ));
                };
                replay_path = Some(PathBuf::from(next));
            }
            other if other.starts_with('-') => {
                return Err(format!("{}: unknown option `{other}`", ERR_DEBUG_ARGS));
            }
            positional => {
                if file_path.is_some() {
                    return Err(format!(
                        "{}: unexpected extra positional argument `{positional}`",
                        ERR_DEBUG_ARGS
                    ));
                }
                file_path = Some(PathBuf::from(positional));
            }
        }
    }

    let mode = match (replay_path, file_path) {
        (Some(_), Some(_)) => {
            return Err(format!(
                "{}: specify either `<file.gift>` or `--replay <trace.gftrec01.json>`, not both",
                ERR_DEBUG_ARGS
            ));
        }
        (Some(trace), None) => Some(DebugMode::TimeTravelReplay(trace)),
        (None, Some(file)) => Some(DebugMode::LiveVm(file)),
        (None, None) => {
            if dap_stdio {
                None
            } else {
                return Err(format!(
                    "{}: expected `<file.gift>`, `--replay <trace>`, or `--dap`",
                    ERR_DEBUG_ARGS
                ));
            }
        }
    };

    Ok(Some(DebugCliOptions { mode, dap_stdio }))
}

fn write_stdout(text: &str) -> Result<(), ExitCode> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}").map_err(|_| GiftExitCode::UsageOrIo.to_exit_code())
}

fn write_stderr(text: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{text}");
}

/// Entrypoint for `giftc debug`.
pub fn cmd_debug(args: &[String]) -> ExitCode {
    let opts = match parse_debug_args(args) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            return match write_stdout(DEBUG_HELP) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr(&msg);
            write_stderr(DEBUG_HELP);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    if opts.dap_stdio {
        let mut server = match &opts.mode {
            None => DapServer::new(),
            Some(DebugMode::LiveVm(path)) => match fs::read_to_string(path) {
                Ok(src) => DapServer::with_live_source(path.display().to_string(), &src),
                Err(err) => {
                    write_stderr(&format!(
                        "{}: failed to read `{}`: {err}",
                        ERR_DEBUG_IO,
                        path.display()
                    ));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
            },
            Some(DebugMode::TimeTravelReplay(trace_path)) => {
                match fs::read_to_string(trace_path)
                    .map_err(|e| {
                        format!(
                            "{}: failed to read `{}`: {e}",
                            ERR_DEBUG_IO,
                            trace_path.display()
                        )
                    })
                    .and_then(|raw| {
                        GftRec01Trace::from_deterministic_json(&raw).map_err(|e| {
                            format!("{}: invalid GFTREC01 trace: {e}", ERR_DEBUG_REPLAY)
                        })
                    })
                    .and_then(|trace| {
                        TimeTravelReplayer::new(trace).map_err(|e| {
                            format!("{}: trace integrity failure: {e}", ERR_DEBUG_REPLAY)
                        })
                    }) {
                    Ok(replayer) => {
                        DapServer::with_replay(replayer, trace_path.display().to_string())
                    }
                    Err(msg) => {
                        write_stderr(&msg);
                        return GiftExitCode::Failure.to_exit_code();
                    }
                }
            }
        };

        let stdin = io::stdin();
        let stdout = io::stdout();
        return match run_dap_stdio_loop(&mut server, stdin.lock(), stdout.lock()) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(err) => {
                write_stderr(&format!(
                    "{}: DAP stdio transport error: {err}",
                    ERR_DEBUG_DAP
                ));
                GiftExitCode::Failure.to_exit_code()
            }
        };
    }

    match opts.mode {
        Some(DebugMode::LiveVm(path)) => match fs::read_to_string(&path) {
            Ok(src) => {
                let session = VmDebugSession::from_source(path.display().to_string(), &src);
                let summary = json!({
                    "mode": "live_vm",
                    "file": path.display().to_string(),
                    "total_steps": session.snapshots.len(),
                    "supports_step_back": true
                });
                match write_stdout(&summary.to_string()) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                }
            }
            Err(err) => {
                write_stderr(&format!(
                    "{}: failed to read `{}`: {err}",
                    ERR_DEBUG_IO,
                    path.display()
                ));
                GiftExitCode::UsageOrIo.to_exit_code()
            }
        },
        Some(DebugMode::TimeTravelReplay(trace_path)) => {
            let raw = match fs::read_to_string(&trace_path) {
                Ok(s) => s,
                Err(err) => {
                    write_stderr(&format!(
                        "{}: failed to read `{}`: {err}",
                        ERR_DEBUG_IO,
                        trace_path.display()
                    ));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
            };
            let trace = match GftRec01Trace::from_deterministic_json(&raw) {
                Ok(t) => t,
                Err(err) => {
                    write_stderr(&format!(
                        "{}: invalid GFTREC01 trace: {err}",
                        ERR_DEBUG_REPLAY
                    ));
                    return GiftExitCode::Failure.to_exit_code();
                }
            };
            let replayer = match TimeTravelReplayer::new(trace) {
                Ok(r) => r,
                Err(err) => {
                    write_stderr(&format!(
                        "{}: trace integrity failure: {err}",
                        ERR_DEBUG_REPLAY
                    ));
                    return GiftExitCode::Failure.to_exit_code();
                }
            };
            let state = replayer.current_state();
            let summary = json!({
                "mode": "time_travel_replay",
                "trace_file": trace_path.display().to_string(),
                "total_frames": replayer.total_frames(),
                "cursor": state.cursor,
                "state_digest_sha256": state.state_digest_sha256,
                "supports_step_back": true
            });
            match write_stdout(&summary.to_string()) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        None => {
            write_stderr(DEBUG_HELP);
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}
