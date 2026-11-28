// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
fn handle_workspace(args: &[String]) -> ExitCode {
    let Some((first, rest)) = args.split_first() else {
        write_stderr_line(WORKSPACE_USAGE);
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    if first == "-h" || first == "--help" {
        return match write_stdout_line(WORKSPACE_USAGE) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
    }

    if matches!(first.as_str(), "check" | "build" | "run") {
        let mode = first.as_str();
        let parsed = match parse_workspace_spine_args(mode, rest) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return match write_stdout_line(WORKSPACE_USAGE) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            Err(msg) => {
                write_stderr_line(&msg);
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
        };
        return match execute_workspace_spine(&parsed) {
            Ok(json) => match write_stdout_line(&json) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            },
            Err((code, msg)) => {
                write_stderr_line(&msg);
                exit_from_u8(code)
            }
        };
    }

    if !rest.is_empty() || first.starts_with('-') {
        write_stderr_line(WORKSPACE_USAGE);
        return GiftExitCode::UsageOrIo.to_exit_code();
    }
    match cmd_workspace(&PathBuf::from(first)) {
        Ok(json) => {
            let enveloped = wrap_raw_json_str_envelope("workspace", true, &json);
            match write_stdout_line(&enveloped) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_repro(args: &[String]) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut epoch: u64 = 1_764_000_000;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "--epoch" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--epoch` requires an integer");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                match val.parse::<u64>() {
                    Ok(n) => epoch = n,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--epoch` value `{val}`"));
                        return GiftExitCode::UsageOrIo.to_exit_code();
                    }
                }
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc repro <dir> [--epoch <N>]") {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc repro`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if dir.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                dir = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(target) = dir else {
        write_stderr_line("error: missing <dir> argument for `giftc repro`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    match cmd_repro(&target, epoch) {
        Ok(json) => {
            let enveloped = wrap_raw_json_str_envelope("repro", true, &json);
            match write_stdout_line(&enveloped) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_project(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc project <file-or-dir> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc project`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if target.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(src) = target else {
        write_stderr_line("error: missing <file-or-dir> argument for `giftc project`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    let out = out_dir.unwrap_or_else(|| PathBuf::from("gift_graphs"));
    match cmd_project(&src, &out) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            GiftExitCode::Ok.to_exit_code()
        }
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_lsp(args: &[String]) -> ExitCode {
    if matches!(args, [arg] if arg == "-h" || arg == "--help") {
        return match write_stdout_line("USAGE: giftc lsp") {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc lsp` does not accept arguments");
        return GiftExitCode::UsageOrIo.to_exit_code();
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    match server::run_stdio_loop(stdin.lock(), stdout.lock()) {
        Ok(()) => GiftExitCode::Ok.to_exit_code(),
        Err(e) => {
            write_stderr_line(&format!("lsp error: {e}"));
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_bindgen(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc bindgen <file-or-dir> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            "--out" | "-o" => {
                let Some(d) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                out_dir = Some(PathBuf::from(d));
                idx += 2;
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc bindgen`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if target.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(src) = target else {
        write_stderr_line("error: missing <file-or-dir> for `giftc bindgen`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    let out = out_dir.unwrap_or_else(|| PathBuf::from("gift_sdk"));
    match cmd_bindgen(&src, &out) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            GiftExitCode::Ok.to_exit_code()
        }
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_docs_sync(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut verify_ssot = false;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc docs-sync [--verify-ssot] [<repo_root>] | giftc docs-sync <dir> --out <dir>",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            "--verify-ssot" => {
                verify_ssot = true;
                idx += 1;
            }
            "--out" | "-o" => {
                let Some(d) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                out_dir = Some(PathBuf::from(d));
                idx += 2;
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc docs-sync`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if target.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                target = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    if let Some(out) = out_dir {
        if verify_ssot {
            write_stderr_line("error: `--verify-ssot` cannot be combined with per-project `--out`");
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
        let Some(src) = target else {
            write_stderr_line("error: missing <dir> for `giftc docs-sync <dir> --out <dir>`");
            return GiftExitCode::UsageOrIo.to_exit_code();
        };
        return match cmd_docs_sync(&src, &out) {
            Ok(json) => {
                let enveloped = wrap_raw_json_str_envelope("docs-sync", true, &json);
                match write_stdout_line(&enveloped) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                }
            }
            Err(err) => {
                write_stderr_line(&err);
                GiftExitCode::Failure.to_exit_code()
            }
        };
    }

    let repo_root = target.unwrap_or_else(|| PathBuf::from("."));
    match gift_cli::cmd_docs_sync_monorepo(&repo_root, verify_ssot) {
        Ok(json) => {
            let enveloped = wrap_raw_json_str_envelope("docs-sync", true, &json);
            match write_stdout_line(&enveloped) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = gift_cli::cli_dispatch::try_dispatch_v27_subcommand(&args) {
        return exit_from_i32(code);
    }
    dispatch(&args)
}
