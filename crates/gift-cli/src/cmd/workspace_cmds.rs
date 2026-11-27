// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
fn handle_workspace(args: &[String]) -> ExitCode {
    if args.is_empty() {
        write_stderr_line(WORKSPACE_USAGE);
        return ExitCode::from(2);
    }
    if args[0] == "-h" || args[0] == "--help" {
        return match write_stdout_line(WORKSPACE_USAGE) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }

    if matches!(args[0].as_str(), "check" | "build" | "run") {
        let mode = args[0].as_str();
        let parsed = match parse_workspace_spine_args(mode, &args[1..]) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return match write_stdout_line(WORKSPACE_USAGE) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            Err(msg) => {
                write_stderr_line(&msg);
                return ExitCode::from(2);
            }
        };
        return match execute_workspace_spine(&parsed) {
            Ok(json) => match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err((code, msg)) => {
                write_stderr_line(&msg);
                ExitCode::from(code)
            }
        };
    }

    if args.len() != 1 {
        write_stderr_line(WORKSPACE_USAGE);
        return ExitCode::from(2);
    }
    match cmd_workspace(&PathBuf::from(&args[0])) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_repro(args: &[String]) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut epoch: u64 = 1_764_000_000;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--epoch" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--epoch` requires an integer");
                    return ExitCode::from(2);
                };
                match val.parse::<u64>() {
                    Ok(n) => epoch = n,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--epoch` value `{val}`"));
                        return ExitCode::from(2);
                    }
                }
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc repro <dir> [--epoch <N>]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                dir = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(target) = dir else {
        write_stderr_line("error: missing <dir> argument for `giftc repro`");
        return ExitCode::from(2);
    };
    match cmd_repro(&target, epoch) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_project(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc project <file-or-dir> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(src) = target else {
        write_stderr_line("error: missing <file-or-dir> argument for `giftc project`");
        return ExitCode::from(2);
    };
    let out = out_dir.unwrap_or_else(|| PathBuf::from("gift_graphs"));
    match cmd_project(&src, &out) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_lsp(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc lsp") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    match server::run_stdio_loop(stdin.lock(), stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            write_stderr_line(&format!("lsp error: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn handle_bindgen(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--out" | "-o" => {
                let Some(d) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(d));
                idx += 2;
            }
            s => {
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(src) = target else {
        write_stderr_line("error: missing <file-or-dir> for `giftc bindgen`");
        return ExitCode::from(2);
    };
    let out = out_dir.unwrap_or_else(|| PathBuf::from("gift_sdk"));
    match cmd_bindgen(&src, &out) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_docs_sync(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut verify_ssot = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--verify-ssot" => {
                verify_ssot = true;
                idx += 1;
            }
            "--out" | "-o" => {
                let Some(d) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(d));
                idx += 2;
            }
            s => {
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    if let Some(out) = out_dir {
        if verify_ssot {
            write_stderr_line("error: `--verify-ssot` cannot be combined with per-project `--out`");
            return ExitCode::from(2);
        }
        let Some(src) = target else {
            write_stderr_line("error: missing <dir> for `giftc docs-sync <dir> --out <dir>`");
            return ExitCode::from(2);
        };
        return match cmd_docs_sync(&src, &out) {
            Ok(json) => match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err(err) => {
                write_stderr_line(&err);
                ExitCode::FAILURE
            }
        };
    }

    let repo_root = target.unwrap_or_else(|| PathBuf::from("."));
    match gift_cli::cmd_docs_sync_monorepo(&repo_root, verify_ssot) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = gift_cli::cli_dispatch::try_dispatch_v27_subcommand(&args[1..]) {
        return ExitCode::from(code as u8);
    }
    dispatch(&args[1..])
}

