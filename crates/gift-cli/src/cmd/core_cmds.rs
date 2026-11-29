// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
const MANIFEST_GIFT_TOML: &str = "gift.toml";
const FILE_SRC_LIB_RS: &str = "src/lib.rs";
const FILE_SRC_MAIN_RS: &str = "src/main.rs";
const FILE_LIB_GIFT: &str = "lib.gift";
const ENTRY_SRC_LIB_GIFT: &str = "src/lib.gift";
const ATTR_NO_STD: &str = "#![no_std]";
const ATTR_FORBID_UNSAFE: &str = "#![forbid(unsafe_code)]";
use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_IR_LEGACY_REQUIRES_FLAG, ERR_E_VER_WALL2_REJECTED,
};

const ERR_E_CLI_JSON: &str = "E-CLI-JSON";
const ERR_E_NOSTD_STD_FORBIDDEN: &str = "E-NOSTD-STD-FORBIDDEN";
const ERR_PREFIX_INV: &str = "E-INV-";
const ERR_PREFIX_LEX: &str = "E-LEX-";
const ERR_PREFIX_LIMIT: &str = "E-LIMIT-";
const ERR_E_LIMIT_CLASS1_VIOLATION: &str = "E-LIMIT-CLASS1-VIOLATION";
const ERR_PREFIX_MIG: &str = "E-MIG-";
const ERR_E_MIG_LEGACY_SURFACE_REMOVED: &str = "E-MIG-LEGACY-SURFACE-REMOVED";
const ERR_E_P1_CHECK: &str = "E-P1-CHECK";
const ERR_PREFIX_SYN: &str = "E-SYN-";
const ERR_PREFIX_TOT: &str = "E-TOT-";
const ERR_PREFIX_TYP: &str = "E-TYP-";
const ERR_PREFIX_VER: &str = "E-VER-";

fn compact_patch_for_code(code: &str) -> String {
    if code.starts_with(ERR_PREFIX_MIG) {
        "migrate to P-1 22-keyword surface via `giftc migrate <file.gift>`".to_string()
    } else if code.starts_with(ERR_PREFIX_SYN) || code.starts_with(ERR_PREFIX_LEX) {
        format!("fix syntax near span and run `giftc explain {code}`")
    } else if code.starts_with(ERR_PREFIX_TYP) {
        format!("align declared types and run `giftc explain {code}`")
    } else if code.starts_with(ERR_PREFIX_LIMIT) {
        format!("fix `[limits.*]` Class 1 law in `gift.toml` and run `giftc explain {code}`")
    } else if code.starts_with(ERR_PREFIX_VER)
        || code.starts_with(ERR_PREFIX_INV)
        || code.starts_with(ERR_PREFIX_TOT)
    {
        format!("strengthen guard/invariant and run `giftc explain {code}`")
    } else {
        format!("inspect span and run `giftc explain {code}`")
    }
}

const MAX_MANIFEST_ANCESTOR_DEPTH: usize = 64;

fn find_nearest_workspace_manifest(start: &Path) -> Option<PathBuf> {
    if start.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_GIFT_TOML) && start.is_file() {
        return Some(start.to_path_buf());
    }
    let mut dir_opt = if start.is_dir() {
        Some(start)
    } else {
        start.parent()
    };
    let mut depth = 0usize;
    while let Some(dir) = dir_opt {
        if depth >= MAX_MANIFEST_ANCESTOR_DEPTH {
            break;
        }
        let candidate = dir.join(MANIFEST_GIFT_TOML);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir_opt = dir.parent();
        depth += 1;
    }
    None
}

fn validate_workspace_manifest_file(
    manifest_path: &Path,
) -> Result<gift_v1_frontend::workspace_manifest::GiftManifest, Vec<String>> {
    let raw = std::fs::read_to_string(manifest_path).map_err(|e| {
        vec![format!(
            "[{ERR_E_IO_READ}] failed to read `{}`: {e}",
            manifest_path.display()
        )]
    })?;
    let manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(&raw)
        .map_err(|err| vec![format!("{err} (`{}`)", manifest_path.display())])?;
    manifest
        .limits
        .validate_class1_laws()
        .map_err(|violations| {
            violations
                .into_iter()
                .map(|v| format!("{v} (`{}`)", manifest_path.display()))
                .collect::<Vec<String>>()
        })?;
    Ok(manifest)
}

fn validate_nearest_workspace_manifest(
    path: &Path,
) -> Result<Option<gift_v1_frontend::workspace_manifest::GiftManifest>, Vec<String>> {
    let Some(manifest_path) = find_nearest_workspace_manifest(path) else {
        return Ok(None);
    };
    validate_workspace_manifest_file(&manifest_path).map(Some)
}

fn find_first_legacy_location(src: &str) -> (usize, usize) {
    const LEGACY_OPS: &[&str] = &["+?", "-?", "*?"];
    const LEGACY_KWS: &[&str] = &["module", "let", "use", "var", "handle"];
    for (idx, raw) in src.lines().enumerate() {
        let code_part = raw.split("//").next().unwrap_or(raw);
        for op in LEGACY_OPS {
            if let Some(col0) = code_part.find(op) {
                return (idx + 1, col0 + 1);
            }
        }
        let trimmed = code_part.trim_start();
        let leading_ws = code_part.len().saturating_sub(trimmed.len());
        let head: String = trimmed
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if LEGACY_KWS.contains(&head.as_str()) {
            return (idx + 1, leading_ws + 1);
        }
    }
    (1, 1)
}

fn parse_formatted_diag_line(
    file: &str,
    line_text: &str,
) -> gift_cli::llm_compact_diag::CompactDiagnostic {
    let (code, rest) = if let Some(after_open) = line_text.strip_prefix('[') {
        if let Some((c, r)) = after_open.split_once("] ") {
            (c.to_string(), r)
        } else {
            (ERR_E_P1_CHECK.to_string(), line_text)
        }
    } else {
        (ERR_E_P1_CHECK.to_string(), line_text)
    };

    let mut line_num: usize = 0;
    let mut col_num: usize = 0;
    let mut message = rest.trim().to_string();

    if let Some((prefix, suffix)) = rest.rsplit_once(" (")
        && let Some(inner) = suffix.strip_suffix(')')
        && let Some((l_str, c_str)) = inner.split_once(':')
        && let (Ok(l), Ok(c)) = (l_str.parse::<usize>(), c_str.parse::<usize>())
    {
        line_num = l;
        col_num = c;
        message = prefix.trim().to_string();
    }

    let patch = compact_patch_for_code(&code);
    gift_cli::llm_compact_diag::CompactDiagnostic {
        code,
        file: file.to_string(),
        line: line_num,
        col: col_num,
        witness: message,
        patch,
    }
}

fn collect_real_llm_compact_diagnostics(
    file_path: &Path,
) -> Result<Vec<gift_cli::llm_compact_diag::CompactDiagnostic>, (GiftExitCode, String)> {
    let src = std::fs::read_to_string(file_path).map_err(|e| {
        (
            GiftExitCode::UsageOrIo,
            format!(
                "{ERR_E_IO_READ}: failed to read `{}`: {e}",
                file_path.display()
            ),
        )
    })?;
    let file_label = file_path.display().to_string();
    let surface = gift_cli::detect_surface(&src);

    if surface == gift_cli::Surface::Legacy {
        let (line, col) = find_first_legacy_location(&src);
        return Ok(vec![gift_cli::llm_compact_diag::CompactDiagnostic {
            code: ERR_E_MIG_LEGACY_SURFACE_REMOVED.to_string(),
            file: file_label,
            line,
            col,
            witness: "retired legacy keyword/operator detected (ADR-068)".to_string(),
            patch: compact_patch_for_code(ERR_E_MIG_LEGACY_SURFACE_REMOVED),
        }]);
    }

    let mut compact: Vec<gift_cli::llm_compact_diag::CompactDiagnostic> = Vec::new();
    let lex_out = gift_v1_frontend::unified_lexer::lex(&src);
    for d in &lex_out.diagnostics {
        compact.push(gift_cli::llm_compact_diag::CompactDiagnostic {
            code: d.code.to_string(),
            file: file_label.clone(),
            line: d.span.line as usize,
            col: d.span.col as usize,
            witness: d.message.clone(),
            patch: compact_patch_for_code(d.code),
        });
    }
    if !compact.is_empty() {
        return Ok(compact);
    }

    let cst = gift_v1_frontend::unified_cst::parse(&lex_out.tokens);
    for d in &cst.diagnostics {
        compact.push(gift_cli::llm_compact_diag::CompactDiagnostic {
            code: d.code.to_string(),
            file: file_label.clone(),
            line: d.span.line as usize,
            col: d.span.col as usize,
            witness: d.message.clone(),
            patch: compact_patch_for_code(d.code),
        });
    }
    if !compact.is_empty() {
        return Ok(compact);
    }

    let hir = gift_v1_frontend::unified_direct_lower::lower_program(&cst);
    for d in &hir.diagnostics {
        compact.push(gift_cli::llm_compact_diag::CompactDiagnostic {
            code: d.code.to_string(),
            file: file_label.clone(),
            line: d.span.line as usize,
            col: d.span.col as usize,
            witness: d.message.clone(),
            patch: compact_patch_for_code(d.code),
        });
    }
    if !compact.is_empty() {
        return Ok(compact);
    }

    if surface == gift_cli::Surface::Unified {
        let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
        if let Err(errs) = frontend.check_p1_end_to_end(&file_label, &src) {
            for err_line in errs {
                compact.push(parse_formatted_diag_line(&file_label, &err_line));
            }
        }
    }

    Ok(compact)
}

fn handle_check(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    let mut deep = false;
    let mut sarif = false;
    let mut llm_compact = false;
    let mut p1_pipeline = false;

    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--deep" => deep = true,
            "--llm-compact" => llm_compact = true,
            "--p1" => p1_pipeline = true,
            "--sarif" => {
                deep = true;
                sarif = true;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc check <file.gift> [--json] [--llm-compact] [--deep] [--sarif] [--p1]",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc check`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                path = Some(PathBuf::from(s));
            }
        }
    }

    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc check`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };

    if let Err(manifest_errs) = validate_nearest_workspace_manifest(&file_path) {
        if llm_compact {
            let file_label = file_path.display().to_string();
            let diags: Vec<gift_cli::llm_compact_diag::CompactDiagnostic> = manifest_errs
                .iter()
                .map(|line| parse_formatted_diag_line(&file_label, line))
                .collect();
            let rendered = gift_cli::llm_compact_diag::render_llm_compact_batch(&diags);
            let _ = write_stdout_line(&rendered);
        } else if json {
            let diags: Vec<CliDiagnosticEntry> = manifest_errs
                .iter()
                .map(|e| CliDiagnosticEntry::new(ERR_E_LIMIT_CLASS1_VIOLATION, "error", e.clone()))
                .collect();
            let payload = serde_json::json!({
                "ok": false,
                "file": file_path.display().to_string(),
                "errors": manifest_errs,
            });
            match wrap_json_envelope_err("check", payload, diags) {
                Ok(rendered) => {
                    let _ = write_stdout_line(&rendered);
                }
                Err((_, msg)) => write_stderr_line(&msg),
            }
        } else {
            write_stderr_line(&manifest_errs.join("\n"));
        }
        return GiftExitCode::Failure.to_exit_code();
    }

    if p1_pipeline {
        let source = match std::fs::read_to_string(&file_path) {
            Ok(s) => s,
            Err(e) => {
                write_stderr_line(&format!(
                    "error: failed to read `{}`: {e}",
                    file_path.display()
                ));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
        };
        return match cmd_p1_pipeline_check(&source) {
            Ok(output) => match write_stdout_line(&output) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            },
            Err(err_output) => {
                write_stderr_line(&err_output);
                GiftExitCode::Failure.to_exit_code()
            }
        };
    }

    if deep {
        return match cmd_check_deep(&file_path, sarif) {
            Ok(output) => match write_stdout_line(&output) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            },
            Err(err_output) => {
                if sarif {
                    let _ = write_stdout_line(&err_output);
                } else {
                    write_stderr_line(&err_output);
                }
                GiftExitCode::Failure.to_exit_code()
            }
        };
    }

    if llm_compact {
        return match collect_real_llm_compact_diagnostics(&file_path) {
            Ok(diags) if diags.is_empty() => {
                let ok_line = format!("OK | {}:0:0 | 0 diagnostics | none", file_path.display());
                match write_stdout_line(&ok_line) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                }
            }
            Ok(diags) => {
                let rendered = gift_cli::llm_compact_diag::render_llm_compact_batch(&diags);
                let _ = write_stdout_line(&rendered);
                GiftExitCode::Failure.to_exit_code()
            }
            Err((code, msg)) => {
                write_stderr_line(&msg);
                code.to_exit_code()
            }
        };
    }

    let check_result = cmd_check(&file_path, json);
    match check_result {
        Ok(output) => {
            let rendered = if json {
                wrap_raw_json_str_envelope("check", true, &output)
            } else {
                output
            };
            match write_stdout_line(&rendered) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        Err(err_output) => {
            if json {
                let enveloped = wrap_raw_json_str_envelope("check", false, &err_output);
                let _ = write_stdout_line(&enveloped);
            } else {
                write_stderr_line(&err_output);
            }
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

const RUN_HELP_TEXT: &str = "\
USAGE:
    giftc run <file.gift> [--fuel <N>] [CAPABILITY FLAGS]

OPTIONS:
    --fuel <N>                    Execution fuel budget (default: 100000)
    --allow-read[=<PATH>,...]     Allow filesystem read access (optional comma-separated paths)
    --allow-write[=<PATH>,...]    Allow filesystem write access (optional comma-separated paths)
    --allow-fs[=<PATH>,...]       Allow filesystem read & write access (alias for --allow-read + --allow-write)
    --allow-net[=<HOST>,...]      Allow network access (optional comma-separated hosts)
    --allow-env[=<VAR>,...]       Allow environment variable reads (optional comma-separated keys)
    --allow-db[=<TARGET>,...]     Allow database access (optional comma-separated targets)
    --allow-run[=<CMD>,...]       Allow subprocess execution (optional comma-separated binaries)
    --allow-console               Allow console output access (`std.console` alias)
    --allow-clock                 Allow wall-clock / monotonic time reads
    --allow-entropy               Allow cryptographic entropy reads
    --allow-all                   Allow all host capabilities (path-traversal guards remain active)";

#[derive(Debug, Clone, PartialEq, Eq)]
struct RunCliArgs {
    file: PathBuf,
    fuel: u64,
    policy: gift_security::capability_policy::HostCapabilityPolicy,
    allow_console: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RunArgError {
    Help,
    Usage(String),
}

fn is_bare_value_capability_flag(flag: &str) -> bool {
    matches!(
        flag,
        "--allow-read"
            | "--allow-write"
            | "--allow-fs"
            | "--allow-net"
            | "--allow-env"
            | "--allow-db"
            | "--allow-run"
    )
}

fn is_equals_capability_flag(flag: &str) -> bool {
    flag.starts_with("--allow-read=")
        || flag.starts_with("--allow-write=")
        || flag.starts_with("--allow-fs=")
        || flag.starts_with("--allow-net=")
        || flag.starts_with("--allow-env=")
        || flag.starts_with("--allow-db=")
        || flag.starts_with("--allow-run=")
}

fn push_capability_flag_or_alias(raw_flag: &str, out: &mut Vec<String>) {
    if raw_flag == "--allow-fs" {
        out.push("--allow-read".to_string());
        out.push("--allow-write".to_string());
    } else if let Some(val) = raw_flag.strip_prefix("--allow-fs=") {
        out.push(format!("--allow-read={val}"));
        out.push(format!("--allow-write={val}"));
    } else {
        out.push(raw_flag.to_string());
    }
}

fn build_host_capability_policy(
    flags: &[String],
) -> Result<
    gift_security::capability_policy::HostCapabilityPolicy,
    gift_security::capability_policy::CapabilityError,
> {
    gift_security::capability_policy::HostCapabilityPolicy::from_cli_flags(flags)
}

fn parse_run_args(args: &[String]) -> Result<RunCliArgs, RunArgError> {
    let mut path: Option<PathBuf> = None;
    let mut fuel: u64 = DEFAULT_FUEL;
    let mut capability_flags: Vec<String> = Vec::new();
    let mut allow_console = false;
    let mut idx = 0;

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "--fuel" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err(RunArgError::Usage(
                        "error: `--fuel` requires an integer argument".to_string(),
                    ));
                };
                fuel = val.parse::<u64>().map_err(|_| {
                    RunArgError::Usage(format!("error: invalid `--fuel` value `{val}`"))
                })?;
                idx += 2;
            }
            s if s.starts_with("--fuel=") => {
                let val = s.strip_prefix("--fuel=").unwrap_or("");
                fuel = val.parse::<u64>().map_err(|_| {
                    RunArgError::Usage(format!("error: invalid `--fuel` value `{val}`"))
                })?;
                idx += 1;
            }
            "-h" | "--help" => return Err(RunArgError::Help),
            "--allow-console" => {
                allow_console = true;
                idx += 1;
            }
            "--allow-all" => {
                allow_console = true;
                capability_flags.push(arg.clone());
                idx += 1;
            }
            "--allow-clock" | "--allow-entropy" => {
                capability_flags.push(arg.clone());
                idx += 1;
            }
            s if is_equals_capability_flag(s) => {
                push_capability_flag_or_alias(s, &mut capability_flags);
                idx += 1;
            }
            s if is_bare_value_capability_flag(s) => {
                let next_is_non_flag = args.get(idx + 1).is_some_and(|n| !n.starts_with('-'));
                let has_later_positional = args
                    .get(idx + 2..)
                    .is_some_and(|tail| tail.iter().any(|item| !item.starts_with('-')));
                if next_is_non_flag
                    && (path.is_some() || has_later_positional)
                    && let Some(val) = args.get(idx + 1)
                {
                    let combined = format!("{s}={val}");
                    push_capability_flag_or_alias(&combined, &mut capability_flags);
                    idx += 2;
                    continue;
                }
                push_capability_flag_or_alias(s, &mut capability_flags);
                idx += 1;
            }
            s if s.starts_with('-') => {
                return Err(RunArgError::Usage(format!(
                    "error: unknown option `{s}` for `giftc run`"
                )));
            }
            s => {
                if path.is_some() {
                    return Err(RunArgError::Usage(format!(
                        "error: unexpected extra argument `{s}`"
                    )));
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file) = path else {
        return Err(RunArgError::Usage(
            "error: missing <file.gift> argument for `giftc run`".to_string(),
        ));
    };

    let policy = build_host_capability_policy(&capability_flags)
        .map_err(|err| RunArgError::Usage(format!("error: {err}")))?;

    Ok(RunCliArgs {
        file,
        fuel,
        policy,
        allow_console,
    })
}

fn run_with_capability_policy(
    file_path: &Path,
    fuel: u64,
    policy: &gift_security::capability_policy::HostCapabilityPolicy,
) -> Result<i128, String> {
    gift_cli::cmd_run_with_policy(file_path, fuel, policy)
}

fn handle_run(args: &[String]) -> ExitCode {
    let parsed = match parse_run_args(args) {
        Ok(parsed) => parsed,
        Err(RunArgError::Help) => {
            return match write_stdout_line(RUN_HELP_TEXT) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(RunArgError::Usage(msg)) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    if let Err(manifest_errs) = validate_nearest_workspace_manifest(&parsed.file) {
        write_stderr_line(&manifest_errs.join("\n"));
        return GiftExitCode::Failure.to_exit_code();
    }

    let run_res = run_with_capability_policy(&parsed.file, parsed.fuel, &parsed.policy);
    match run_res {
        Ok(result) => match write_stdout_line(&result.to_string()) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BuildTargetKind {
    StdBin,
    StdLib,
    NoStdEmbedded,
    NoStdWasm,
}

impl BuildTargetKind {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "std-bin" | "stdbin" | "bin" | "app" | "service" | "native" => Ok(Self::StdBin),
            "std-lib" | "stdlib" | "lib" | "library" => Ok(Self::StdLib),
            "embedded" | "nostd-embedded" | "no-std-embedded" | "no_std" | "nostd"
            | "embedded-nostd" => Ok(Self::NoStdEmbedded),
            "wasm" | "wasm32" | "nostd-wasm" | "no-std-wasm" | "wasm32-unknown-unknown" => {
                Ok(Self::NoStdWasm)
            }
            other => Err(format!(
                "error: unknown build target `{other}` (expected `std-bin`, `std-lib`, `embedded`, or `wasm`)"
            )),
        }
    }

    const fn is_no_std(self) -> bool {
        matches!(self, Self::NoStdEmbedded | Self::NoStdWasm)
    }

    const fn emits_main_rs(self) -> bool {
        matches!(self, Self::StdBin)
    }
}

fn infer_build_target_kind(
    manifest: Option<&gift_v1_frontend::workspace_manifest::GiftManifest>,
    file_path: Option<&Path>,
    src: Option<&str>,
) -> Result<BuildTargetKind, String> {
    if let Some(m) = manifest {
        let mut declared_kinds = BTreeSet::new();
        for name in &m.declared_target_profiles {
            let kind = if name.contains("wasm") {
                BuildTargetKind::NoStdWasm
            } else if name.contains("embedded")
                || m.limits
                    .targets
                    .get(name)
                    .is_some_and(|limits| limits.max_heap_bytes == Some(0))
            {
                BuildTargetKind::NoStdEmbedded
            } else {
                BuildTargetKind::StdBin
            };
            declared_kinds.insert(kind);
        }
        if declared_kinds.len() > 1 {
            return Err(format!(
                "E-BUILD-TARGET-AMBIGUOUS: `gift.toml` declares multiple target profiles; select one with `--target`"
            ));
        }
        if let Some(kind) = declared_kinds.into_iter().next() {
            if kind == BuildTargetKind::StdBin
                && m.package
                    .as_ref()
                    .and_then(|package| package.entry.as_deref())
                    == Some(ENTRY_SRC_LIB_GIFT)
            {
                return Ok(BuildTargetKind::StdLib);
            }
            return Ok(kind);
        }
        if m.package.as_ref().and_then(|p| p.entry.as_deref()) == Some(ENTRY_SRC_LIB_GIFT) {
            return Ok(BuildTargetKind::StdLib);
        }
    }
    if let Some(path) = file_path
        && path.file_name().and_then(|n| n.to_str()) == Some(FILE_LIB_GIFT)
    {
        let has_main = src.is_some_and(|s| s.contains("fn main(") || s.contains("decide main("));
        if !has_main {
            return Ok(BuildTargetKind::StdLib);
        }
    }
    Ok(BuildTargetKind::StdBin)
}

fn resolve_build_target_kind(
    explicit_target: Option<BuildTargetKind>,
    manifest: Option<&gift_v1_frontend::workspace_manifest::GiftManifest>,
    file_path: Option<&Path>,
    src: Option<&str>,
) -> Result<BuildTargetKind, String> {
    explicit_target.map_or_else(|| infer_build_target_kind(manifest, file_path, src), Ok)
}

fn verify_nostd_rust0_clean(lib_rs: &str) -> Result<(), String> {
    if !lib_rs.contains(ATTR_NO_STD) {
        return Err(format!(
            "{ERR_E_NOSTD_STD_FORBIDDEN}: `#![no_std]` attribute missing from emitted crate"
        ));
    }
    for (idx, line) in lib_rs.lines().enumerate() {
        let code = line.split("//").next().unwrap_or(line);
        if code.contains("std::") {
            return Err(format!(
                "{ERR_E_NOSTD_STD_FORBIDDEN}: `#![no_std]` target forbids `std::` on line {}",
                idx + 1
            ));
        }
    }
    Ok(())
}

fn format_lib_rs_for_target(rust_body: &str, target_kind: BuildTargetKind) -> String {
    let trimmed = rust_body.trim_start();
    let mut out = String::with_capacity(rust_body.len() + 64);
    if target_kind.is_no_std() && !trimmed.contains(ATTR_NO_STD) {
        out.push_str(ATTR_NO_STD);
        out.push('\n');
    }
    if !trimmed.starts_with(ATTR_FORBID_UNSAFE) && !trimmed.contains(ATTR_FORBID_UNSAFE) {
        out.push_str(ATTR_FORBID_UNSAFE);
        out.push('\n');
    }
    if !out.is_empty() && !trimmed.starts_with(ATTR_FORBID_UNSAFE) {
        out.push('\n');
    }
    out.push_str(trimmed);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn verify_build_rust0_wall2(lib_rs: &str) -> Result<(), String> {
    gift_verifier::rust0_ast_verifier::verify_rust0_source(
        lib_rs,
        gift_verifier::rust0_ast_verifier::Rust0Config::default(),
    )
    .map(|_| ())
    .map_err(|violations| {
        let details = violations
            .into_iter()
            .map(|v| format!("[{}] ({}) {}", v.code, v.context, v.detail))
            .collect::<Vec<_>>()
            .join("; ");
        format!("{ERR_E_VER_WALL2_REJECTED}: emitted Rust-0 failed Wall 2 verification: {details}")
    })
}

fn strip_bin_section_from_cargo_toml(cargo_src: &str) -> String {
    let mut out = String::with_capacity(cargo_src.len());
    let mut skipping_bin = false;
    for line in cargo_src.lines() {
        let trimmed = line.trim();
        if trimmed == "[[bin]]" {
            skipping_bin = true;
            continue;
        }
        if skipping_bin && trimmed.starts_with('[') {
            skipping_bin = false;
        }
        if !skipping_bin {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn remove_main_rs_if_present(target_dir: &Path) -> Result<(), String> {
    let main_path = target_dir.join(FILE_SRC_MAIN_RS);
    if main_path.exists() {
        std::fs::remove_file(&main_path).map_err(|e| {
            format!(
                "error: failed to remove disallowed `{}` for library/no_std target: {e}",
                main_path.display()
            )
        })?;
    }
    Ok(())
}

fn finalize_crate_for_target(
    target_dir: &Path,
    files: Vec<String>,
    target_kind: BuildTargetKind,
) -> Result<Vec<String>, String> {
    if target_kind.emits_main_rs() {
        return Ok(files);
    }

    remove_main_rs_if_present(target_dir)?;

    let cargo_path = target_dir.join(MANIFEST_CARGO_TOML);
    if cargo_path.is_file() {
        let raw_cargo = std::fs::read_to_string(&cargo_path).map_err(|e| {
            format!(
                "[{ERR_E_IO_READ}] failed to read `{}`: {e}",
                cargo_path.display()
            )
        })?;
        let stripped = strip_bin_section_from_cargo_toml(&raw_cargo);
        std::fs::write(&cargo_path, stripped)
            .map_err(|e| format!("error: failed to write `{}`: {e}", cargo_path.display()))?;
    }

    let lib_path = target_dir.join(FILE_SRC_LIB_RS);
    if target_kind.is_no_std() && lib_path.is_file() {
        let raw_lib = std::fs::read_to_string(&lib_path).map_err(|e| {
            format!(
                "[{ERR_E_IO_READ}] failed to read `{}`: {e}",
                lib_path.display()
            )
        })?;
        let updated_lib = format_lib_rs_for_target(&raw_lib, target_kind);
        verify_nostd_rust0_clean(&updated_lib)?;
        verify_build_rust0_wall2(&updated_lib)?;
        std::fs::write(&lib_path, updated_lib)
            .map_err(|e| format!("error: failed to write `{}`: {e}", lib_path.display()))?;
    }

    let main_suffix_unix = FILE_SRC_MAIN_RS;
    let main_suffix_win = "src\\main.rs";
    Ok(files
        .into_iter()
        .filter(|p| !p.ends_with(main_suffix_unix) && !p.ends_with(main_suffix_win))
        .collect())
}

fn build_single_file_for_target(
    file_path: &Path,
    target_dir: &Path,
    target_kind: BuildTargetKind,
) -> Result<Vec<String>, String> {
    if target_kind == BuildTargetKind::StdBin {
        return cmd_build(file_path, target_dir);
    }

    let src = gift_cli::read_file_to_string_bounded(file_path, gift_cli::MAX_FILE_BYTES as u64)?;
    match gift_cli::detect_surface(&src) {
        gift_cli::Surface::Legacy => Err(format!(
            "[{ERR_E_MIG_LEGACY_SURFACE_REMOVED}] 30-keyword surface was removed per ADR-068; migrate to the P-1/v2.4 surface"
        )),
        gift_cli::Surface::V24 => {
            let files = cmd_build(file_path, target_dir)?;
            finalize_crate_for_target(target_dir, files, target_kind)
        }
        gift_cli::Surface::Unified => {
            let profile = match target_kind {
                BuildTargetKind::StdBin | BuildTargetKind::StdLib => {
                    gift_v1_frontend::three_zone_rust0::TargetProfile::Native
                }
                BuildTargetKind::NoStdEmbedded => {
                    gift_v1_frontend::three_zone_rust0::TargetProfile::EmbeddedNoStd
                }
                BuildTargetKind::NoStdWasm => {
                    gift_v1_frontend::three_zone_rust0::TargetProfile::Wasm32
                }
            };
            let entrypoint_override = (target_kind == BuildTargetKind::StdLib)
                .then_some(gift_v1_frontend::three_zone_rust0::EntrypointDescriptor::LibraryOnly);
            gift_cli::cmd_build_unified_with_options(
                file_path,
                target_dir,
                gift_v1_frontend::three_zone_rust0::ProjectionTopology::SingleCrateMultiMod,
                profile,
                entrypoint_override,
            )
        }
    }
}

fn handle_build(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut workspace_manifest: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut explicit_target: Option<BuildTargetKind> = None;
    let mut idx = 0;

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "--workspace" => {
                let Some(m) = args.get(idx + 1) else {
                    write_stderr_line("error: `--workspace` requires a gift.toml path");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                workspace_manifest = Some(PathBuf::from(m));
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "--target" => {
                let Some(raw) = args.get(idx + 1) else {
                    write_stderr_line(
                        "error: `--target` requires one of `std-bin`, `std-lib`, `embedded`, `wasm`",
                    );
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                match BuildTargetKind::parse(raw) {
                    Ok(kind) => explicit_target = Some(kind),
                    Err(msg) => {
                        write_stderr_line(&msg);
                        return GiftExitCode::UsageOrIo.to_exit_code();
                    }
                }
                idx += 2;
            }
            s if s.starts_with("--target=") => {
                let raw = s.strip_prefix("--target=").unwrap_or("");
                match BuildTargetKind::parse(raw) {
                    Ok(kind) => explicit_target = Some(kind),
                    Err(msg) => {
                        write_stderr_line(&msg);
                        return GiftExitCode::UsageOrIo.to_exit_code();
                    }
                }
                idx += 1;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc build <file.gift> [--out <dir> | -o <dir>] [--target <std-bin|std-lib|embedded|wasm>]",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc build`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("gift_out"));
    if let Some(manifest_path) = workspace_manifest {
        let manifest = match validate_workspace_manifest_file(&manifest_path) {
            Ok(m) => m,
            Err(manifest_errs) => {
                write_stderr_line(&manifest_errs.join("\n"));
                return GiftExitCode::Failure.to_exit_code();
            }
        };
        let target_kind =
            match resolve_build_target_kind(explicit_target, Some(&manifest), None, None) {
                Ok(kind) => kind,
                Err(error) => {
                    write_stderr_line(&error);
                    return GiftExitCode::Failure.to_exit_code();
                }
            };
        let built = cmd_build_workspace(&manifest_path, &target_dir)
            .and_then(|files| finalize_crate_for_target(&target_dir, files, target_kind));
        return match built {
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
        };
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc build`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };

    let manifest_opt = match validate_nearest_workspace_manifest(&file_path) {
        Ok(m) => m,
        Err(manifest_errs) => {
            write_stderr_line(&manifest_errs.join("\n"));
            return GiftExitCode::Failure.to_exit_code();
        }
    };

    let src_opt = std::fs::read_to_string(&file_path).ok();
    let target_kind = match resolve_build_target_kind(
        explicit_target,
        manifest_opt.as_ref(),
        Some(&file_path),
        src_opt.as_deref(),
    ) {
        Ok(kind) => kind,
        Err(error) => {
            write_stderr_line(&error);
            return GiftExitCode::Failure.to_exit_code();
        }
    };

    let build_res = build_single_file_for_target(&file_path, &target_dir, target_kind);
    match build_res {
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

fn handle_verify(args: &[String]) -> ExitCode {
    let proof_arg = match args {
        [arg] if arg == "-h" || arg == "--help" => {
            return match write_stdout_line("USAGE: giftc verify <proof.gfc1.json>") {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        [arg] if !arg.starts_with('-') => arg,
        _ => {
            write_stderr_line(
                "error: `giftc verify` expects exactly one <proof.gfc1.json> argument",
            );
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    let proof_path = PathBuf::from(proof_arg);
    if let Err(manifest_errs) = validate_nearest_workspace_manifest(&proof_path) {
        write_stderr_line(&manifest_errs.join("\n"));
        return GiftExitCode::Failure.to_exit_code();
    }
    match cmd_verify_gfc1(&proof_path) {
        Ok(receipt_json) => {
            let enveloped = wrap_raw_json_str_envelope("verify", true, &receipt_json);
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

fn handle_doctor(args: &[String]) -> ExitCode {
    if matches!(args, [arg] if arg == "-h" || arg == "--help") {
        return match write_stdout_line("USAGE: giftc doctor") {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc doctor` does not accept positional arguments");
        return GiftExitCode::UsageOrIo.to_exit_code();
    }

    match cmd_doctor() {
        Ok(report_json) => {
            let enveloped = wrap_raw_json_str_envelope("doctor", true, &report_json);
            match write_stdout_line(&enveloped) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        Err(err_report) => {
            write_stderr_line(&err_report);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_fmt(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut check_only = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check_only = true,
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc fmt <file.gift> [--check]") {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc fmt`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                path = Some(PathBuf::from(s));
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc fmt`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    let fmt_res = cmd_fmt(&file_path, check_only);
    match fmt_res {
        Ok(out) => match write_stdout_line(&out) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            GiftExitCode::Failure.to_exit_code()
        }
    }
}

fn handle_doc(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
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
                    "USAGE: giftc doc <file.gift> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc doc`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc doc`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("gift_docs"));
    match cmd_doc(&file_path, &target_dir) {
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

fn handle_test(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut seeds: usize = 32;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "--seeds" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--seeds` requires an integer");
                    return GiftExitCode::UsageOrIo.to_exit_code();
                };
                match val.parse::<usize>() {
                    Ok(n) => seeds = n,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--seeds` value `{val}`"));
                        return GiftExitCode::UsageOrIo.to_exit_code();
                    }
                }
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc test <file.gift> [--seeds <N>]") {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc test`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc test`");
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    let test_res = cmd_test_dst(&file_path, seeds);
    match test_res {
        Ok(json) => {
            let enveloped = wrap_raw_json_str_envelope("test", true, &json);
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

const WORKSPACE_USAGE: &str = "\
USAGE:
    giftc workspace <gift.toml>
    giftc workspace <check|build|run> <dir_or_files...> [--entry <fn_name>] [--out <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkspaceSpineArgs {
    mode: String,
    inputs: Vec<PathBuf>,
    entry: String,
    out_dir: Option<PathBuf>,
}

fn parse_workspace_spine_args(
    mode: &str,
    args: &[String],
) -> Result<Option<WorkspaceSpineArgs>, String> {
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut entry = "main".to_string();
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--entry" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--entry` requires a function name".to_string());
                };
                entry = val.clone();
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--out` requires a directory argument".to_string());
                };
                out_dir = Some(PathBuf::from(val));
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!(
                    "error: unknown option `{s}` for `giftc workspace {mode}`"
                ));
            }
            s => {
                inputs.push(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    if inputs.is_empty() {
        return Err(format!(
            "error: missing <dir_or_files...> argument for `giftc workspace {mode}`"
        ));
    }

    Ok(Some(WorkspaceSpineArgs {
        mode: mode.to_string(),
        inputs,
        entry,
        out_dir,
    }))
}

fn collect_gift_paths_recursive(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("error: failed to read directory `{}`: {e}", dir.display()))?;
    let mut child_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| format!("error: failed to read entry in `{}`: {e}", dir.display()))?;
        child_paths.insert(entry.path());
    }
    for path in child_paths {
        if path.is_dir() {
            collect_gift_paths_recursive(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("gift") {
            out.insert(path);
        }
    }
    Ok(())
}

fn collect_gift_source_files(inputs: &[PathBuf]) -> Result<Vec<SourceFile>, String> {
    let mut sorted_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for input in inputs {
        if input.is_dir() {
            collect_gift_paths_recursive(input, &mut sorted_paths)?;
        } else if input.is_file() {
            sorted_paths.insert(input.clone());
        } else {
            return Err(format!("error: path `{}` does not exist", input.display()));
        }
    }

    if sorted_paths.is_empty() {
        return Err("error: no `.gift` files found in the provided paths".to_string());
    }

    let mut files = Vec::with_capacity(sorted_paths.len());
    for path in sorted_paths {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("error: failed to read `{}`: {e}", path.display()))?;
        files.push(SourceFile {
            path: path.display().to_string(),
            content,
        });
    }
    Ok(files)
}

fn sanitize_identifier(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        trimmed
    } else {
        format!("gift_{trimmed}")
    }
}

fn execute_workspace_spine(parsed: &WorkspaceSpineArgs) -> Result<String, (u8, String)> {
    let mut manifests_to_validate: BTreeSet<PathBuf> = BTreeSet::new();
    for input in &parsed.inputs {
        if let Some(manifest_path) = find_nearest_workspace_manifest(input) {
            manifests_to_validate.insert(manifest_path);
        }
    }
    for manifest_path in manifests_to_validate {
        if let Err(manifest_errs) = validate_workspace_manifest_file(&manifest_path) {
            return Err((GiftExitCode::Failure as u8, manifest_errs.join("\n")));
        }
    }

    let files =
        collect_gift_source_files(&parsed.inputs).map_err(|e| (GiftExitCode::Failure as u8, e))?;
    let crate_name = parsed
        .out_dir
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_workspace"))
        .unwrap_or_else(|| "gift_workspace".to_string());

    let compiled =
        gift_v1_frontend::spine_workspace_compiler::compile_workspace_spine(&crate_name, &files)
            .map_err(|diags| {
                let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
                (GiftExitCode::Failure as u8, rendered.join("\n"))
            })?;

    match parsed.mode.as_str() {
        "check" => {
            let report = serde_json::json!({
                "ok": true,
                "mode": "check",
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": compiled.check_report.stages_passed,
                "module_count": compiled.check_report.module_count,
                "wall2_designs_verified": compiled.check_report.wall2_designs_verified,
                "hot_path_zero_alloc": compiled.rust_artifact.hot_path_zero_alloc,
                "clones_eliminated": compiled.rust_artifact.clones_eliminated,
            });
            wrap_json_envelope_ok("workspace", report)
        }
        "build" => {
            let emitted_rust0_path = if let Some(ref out_dir) = parsed.out_dir {
                let src_dir = out_dir.join("src");
                std::fs::create_dir_all(&src_dir).map_err(|e| {
                    (
                        GiftExitCode::UsageOrIo as u8,
                        format!("error: failed to create `{}`: {e}", src_dir.display()),
                    )
                })?;
                let cargo_path = out_dir.join(MANIFEST_CARGO_TOML);
                let lib_path = src_dir.join("lib.rs");
                std::fs::write(&cargo_path, &compiled.rust_artifact.cargo_toml).map_err(|e| {
                    (
                        GiftExitCode::UsageOrIo as u8,
                        format!("error: failed to write `{}`: {e}", cargo_path.display()),
                    )
                })?;
                std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs).map_err(|e| {
                    (
                        GiftExitCode::UsageOrIo as u8,
                        format!("error: failed to write `{}`: {e}", lib_path.display()),
                    )
                })?;
                Some(lib_path.display().to_string())
            } else {
                None
            };

            let report = serde_json::json!({
                "ok": true,
                "mode": "build",
                "crate_name": crate_name,
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": compiled.check_report.stages_passed,
                "emitted_rust0_path": emitted_rust0_path,
                "lib_rs_bytes": compiled.rust_artifact.lib_rs.len(),
                "hot_path_zero_alloc": compiled.rust_artifact.hot_path_zero_alloc,
                "clones_eliminated": compiled.rust_artifact.clones_eliminated,
            });
            wrap_json_envelope_ok("workspace", report)
        }
        "run" => {
            let vm_run = gift_v1_frontend::spine_workspace_compiler::run_workspace_on_vm(
                &files,
                &parsed.entry,
            )
            .map_err(|diags| {
                let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
                (GiftExitCode::Failure as u8, rendered.join("\n"))
            })?;

            let mut stages_passed = compiled.check_report.stages_passed;
            if !stages_passed.iter().any(|s| s == "stage6_vm") {
                stages_passed.push("stage6_vm".to_string());
            }

            let report = serde_json::json!({
                "ok": true,
                "mode": "run",
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": stages_passed,
                "entry": vm_run.entry_fn,
                "value": format!("{:?}", vm_run.value),
                "fuel_used": vm_run.fuel_used,
                "wcf_upper": vm_run.wcf_upper,
            });
            wrap_json_envelope_ok("workspace", report)
        }
        other => Err((
            GiftExitCode::UsageOrIo as u8,
            format!("error: unknown workspace mode `{other}`"),
        )),
    }
}

/// Enforces explicit opt-in before processing legacy 30-keyword / legacy-IR source
/// in IR/spine pipelines (`E-IR-LEGACY-REQUIRES-FLAG`).
pub fn guard_legacy_ir_mode(src: &str, allow_legacy_ir: bool) -> Result<(), String> {
    if gift_cli::detect_surface(src) == gift_cli::Surface::Legacy && !allow_legacy_ir {
        return Err(format!(
            "{ERR_E_IR_LEGACY_REQUIRES_FLAG}: legacy IR compatibility mode requires explicit `--allow-legacy-ir` flag; migrate to canonical P-1 syntax via `giftc migrate`"
        ));
    }
    Ok(())
}

/// Checks and emits Rust-0 through the unified P-1 Single-Spine pipeline
/// on a P-1 `.gift` source string and returns a deterministic JSON report.
pub fn cmd_p1_pipeline_check(source: &str) -> Result<String, String> {
    guard_legacy_ir_mode(source, false)?;
    let (report, _) = gift_v1_frontend::spine_driver::spine_p1_build_source("p1_cli_pipeline", source)
        .map_err(|errs| errs.join("\n"))?;
    let payload = serde_json::json!({
        "ok": true,
        "pipeline": "p1_single_spine",
        "hir_types": report.hir_types,
        "hir_fns": report.hir_fns,
        "hir_units": report.hir_units,
        "mir_stack_bytes": report.mir_stack_bytes,
        "wall2_tag": report.wall2_tag,
        "rust0_bytes": report.rust0_bytes,
        "vm_steps": report.vm_steps,
    });
    GiftCliJsonEnvelope::ok_json("check", payload)
        .to_canonical_json()
        .map_err(|e| format!("{ERR_E_CLI_JSON}: {e}"))
}

#[cfg(test)]
mod p1_pipeline_cmd_tests {
    use super::*;

    #[test]
    fn cmd_p1_pipeline_check_runs_full_single_spine_and_rejects_invalid_surface() {
        let valid = r#"
type Order(id: Int, amount: Int)

unit Vault {
    balance: Int = 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4 else {
            false
        }
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}
"#;
        let json_out = cmd_p1_pipeline_check(valid)
            .expect("valid P-1 source must pass full CLI single-spine pipeline");
        assert!(json_out.contains("\"schema\":\"gift.cli.envelope.v1\""));
        assert!(json_out.contains("\"ok\":true"));
        assert!(json_out.contains("\"pipeline\":\"p1_single_spine\""));
        assert!(json_out.contains("\"hir_types\":1"));
        assert!(json_out.contains("\"hir_fns\":1"));
        assert!(json_out.contains("\"hir_units\":1"));
        assert!(json_out.contains("GFC1-V2-P1:"));

        let invalid = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let err = cmd_p1_pipeline_check(invalid)
            .expect_err("invalid P-1 source must be rejected by CLI single-spine pipeline");
        assert!(!err.is_empty());
    }

    #[test]
    fn legacy_ir_guard_emits_e_ir_legacy_requires_flag_without_opt_in() {
        let legacy_src = "module legacy;\npub fn main() -> Int { let x = 1 +? 2; return x; }\n";
        let guard_err = guard_legacy_ir_mode(legacy_src, false)
            .expect_err("legacy IR without opt-in flag must fail closed");
        assert!(
            guard_err.starts_with(&format!("{ERR_E_IR_LEGACY_REQUIRES_FLAG}:")),
            "unexpected guard error: {guard_err}"
        );
        assert!(guard_legacy_ir_mode(legacy_src, true).is_ok());

        let pipeline_err = cmd_p1_pipeline_check(legacy_src)
            .expect_err("p1 pipeline must reject legacy IR without flag");
        assert!(
            pipeline_err.starts_with(&format!("{ERR_E_IR_LEGACY_REQUIRES_FLAG}:")),
            "unexpected pipeline error: {pipeline_err}"
        );

        let dir =
            std::env::temp_dir().join(format!("gift_cli_legacy_ir_guard_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let legacy_file = dir.join("legacy.gift");
        std::fs::write(&legacy_file, legacy_src).expect("write legacy.gift");
        let lp = legacy_file.to_string_lossy().to_string();
        assert_eq!(handle_spine(&["check".to_string(), lp]), ExitCode::FAILURE);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nearest_workspace_manifest_enforces_class1_laws_on_check() {
        let dir = std::env::temp_dir().join(format!(
            "gift_cli_manifest_class1_laws_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let src_dir = dir.join("src");
        std::fs::create_dir_all(&src_dir).expect("create temp src dir");

        let gift_file = src_dir.join("main.gift");
        std::fs::write(&gift_file, "fn main() -> Int {\n    42\n}\n").expect("write main.gift");

        let invalid_toml = r#"[package]
name = "demo"
version = "0.1.0"

[limits.observe]
ring_cap = 30
"#;
        let manifest_path = dir.join("gift.toml");
        std::fs::write(&manifest_path, invalid_toml).expect("write invalid gift.toml");

        let errs = validate_nearest_workspace_manifest(&gift_file)
            .expect_err("invalid ring_cap must violate Class 1 laws");
        assert!(
            errs.iter()
                .any(|e| e.contains(ERR_E_LIMIT_CLASS1_VIOLATION)),
            "expected {ERR_E_LIMIT_CLASS1_VIOLATION}, got: {errs:?}"
        );
        let gp = gift_file.to_string_lossy().to_string();
        assert_eq!(handle_check(std::slice::from_ref(&gp)), ExitCode::FAILURE);

        let valid_toml = r#"[package]
name = "demo"
version = "0.1.0"

[limits.observe]
ring_cap = 128
"#;
        std::fs::write(&manifest_path, valid_toml).expect("write valid gift.toml");
        assert!(validate_nearest_workspace_manifest(&gift_file).is_ok());
        assert_eq!(handle_check(&[gp]), ExitCode::SUCCESS);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_args_default_policy_is_deny_all_and_backward_compatible() {
        let parsed =
            parse_run_args(&["app.gift".to_string()]).expect("default giftc run <file> must parse");
        assert_eq!(parsed.file, PathBuf::from("app.gift"));
        assert_eq!(parsed.fuel, DEFAULT_FUEL);
        assert_eq!(
            parsed.policy,
            gift_security::capability_policy::HostCapabilityPolicy::deny_all()
        );
        assert!(parsed.policy.check_read("/tmp/a").is_err());
        assert!(parsed.policy.check_net("api.example.com").is_err());
        assert!(parsed.policy.check_clock().is_err());
        assert!(parsed.policy.check_entropy().is_err());

        let dir =
            std::env::temp_dir().join(format!("gift_cli_run_default_cap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let gift_file = dir.join("main.gift");
        std::fs::write(&gift_file, "fn main() -> Int {\n    42\n}\n").expect("write main.gift");
        let gp = gift_file.to_string_lossy().to_string();
        assert_eq!(handle_run(&[gp]), ExitCode::SUCCESS);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_args_parses_all_deno_style_capability_flags() {
        use gift_security::capability_policy::{CapabilityScope, HostCapabilityPolicy};

        let parsed = parse_run_args(&[
            "app.gift".to_string(),
            "--fuel".to_string(),
            "5000".to_string(),
            "--allow-read=/tmp,/var".to_string(),
            "--allow-write".to_string(),
            "/out".to_string(),
            "--allow-net=api.example.com".to_string(),
            "--allow-env=HOME".to_string(),
            "--allow-db=primary".to_string(),
            "--allow-run=git".to_string(),
            "--allow-clock".to_string(),
            "--allow-entropy".to_string(),
        ])
        .expect("all scoped capability flags must parse");

        assert_eq!(parsed.fuel, 5000);
        assert!(parsed.policy.check_read("/tmp/file.txt").is_ok());
        assert!(parsed.policy.check_read("/etc/passwd").is_err());
        assert!(parsed.policy.check_write("/out/report.json").is_ok());
        assert!(parsed.policy.check_net("api.example.com").is_ok());
        assert!(parsed.policy.check_net("evil.example.net").is_err());
        assert!(parsed.policy.check_env("HOME").is_ok());
        assert!(parsed.policy.check_db("primary").is_ok());
        assert!(parsed.policy.check_run("git").is_ok());
        assert!(parsed.policy.check_clock().is_ok());
        assert!(parsed.policy.check_entropy().is_ok());

        let bare_before = parse_run_args(&["--allow-read".to_string(), "app.gift".to_string()])
            .expect("bare --allow-read before file must parse");
        assert_eq!(bare_before.file, PathBuf::from("app.gift"));
        assert_eq!(bare_before.policy.read, CapabilityScope::AllowAll);

        let all_parsed = parse_run_args(&["app.gift".to_string(), "--allow-all".to_string()])
            .expect("--allow-all must parse");
        assert_eq!(all_parsed.policy, HostCapabilityPolicy::allow_all());
    }

    #[test]
    fn run_args_rejects_malformed_capability_flags_fail_closed() {
        use gift_security::capability_policy::ERR_E_SEC_INVALID_CAPABILITY_FLAG;

        let err = parse_run_args(&[
            "app.gift".to_string(),
            "--allow-read=../etc/passwd".to_string(),
        ])
        .expect_err("path traversal in --allow-read must fail closed");
        match err {
            RunArgError::Usage(msg) => assert!(
                msg.contains(ERR_E_SEC_INVALID_CAPABILITY_FLAG),
                "expected {ERR_E_SEC_INVALID_CAPABILITY_FLAG}, got: {msg}"
            ),
            RunArgError::Help => panic!("unexpected Help error"),
        }

        let empty_err = parse_run_args(&["app.gift".to_string(), "--allow-net=".to_string()])
            .expect_err("empty allowlist must fail closed");
        assert!(matches!(empty_err, RunArgError::Usage(_)));

        assert_eq!(
            handle_run(&[
                "app.gift".to_string(),
                "--allow-read=../etc/passwd".to_string(),
            ]),
            GiftExitCode::UsageOrIo.to_exit_code()
        );
    }

    #[test]
    fn run_with_capability_policy_enforces_cli_allow_flags_end_to_end() {
        use gift_security::capability_policy::{ERR_E_SEC_CAPABILITY_DENIED, HostCapabilityPolicy};

        let tmp =
            std::env::temp_dir().join(format!("gift_core_cmds_cap_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create temp dir");

        let net_file = tmp.join("net_app.gift");
        std::fs::write(
            &net_file,
            "bind std.net
fn main() -> Int {
  99
}
",
        )
        .expect("write net_app.gift");

        let denied =
            run_with_capability_policy(&net_file, DEFAULT_FUEL, &HostCapabilityPolicy::deny_all())
                .expect_err("default deny_all() must block std.net");
        assert!(
            denied.contains(ERR_E_SEC_CAPABILITY_DENIED),
            "got: {denied}"
        );

        let parsed = parse_run_args(&[
            net_file.display().to_string(),
            "--allow-net=api.example.com".to_string(),
        ])
        .expect("parse --allow-net");
        let val = run_with_capability_policy(&parsed.file, parsed.fuel, &parsed.policy)
            .expect("scoped --allow-net must allow std.net module execution");
        assert_eq!(val, 99);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn run_args_accepts_allow_fs_and_allow_console_aliases() {
        use gift_security::capability_policy::{
            CapabilityScope, ERR_E_SEC_INVALID_CAPABILITY_FLAG,
        };

        let bare_fs = parse_run_args(&[
            "app.gift".to_string(),
            "--allow-fs".to_string(),
            "--allow-console".to_string(),
        ])
        .expect("bare --allow-fs and --allow-console must parse cleanly");
        assert_eq!(bare_fs.policy.read, CapabilityScope::AllowAll);
        assert_eq!(bare_fs.policy.write, CapabilityScope::AllowAll);
        assert!(bare_fs.allow_console);

        let scoped_fs = parse_run_args(&[
            "app.gift".to_string(),
            "--allow-fs=/tmp,/var/data".to_string(),
            "--allow-console".to_string(),
        ])
        .expect("scoped --allow-fs=... must parse cleanly");
        assert!(scoped_fs.policy.check_read("/tmp/a.txt").is_ok());
        assert!(scoped_fs.policy.check_write("/var/data/b.txt").is_ok());
        assert!(scoped_fs.policy.check_read("/etc/passwd").is_err());
        assert!(scoped_fs.policy.check_write("/etc/passwd").is_err());
        assert!(scoped_fs.allow_console);

        let positional_fs = parse_run_args(&[
            "--allow-fs".to_string(),
            "/sandbox".to_string(),
            "app.gift".to_string(),
        ])
        .expect("positional --allow-fs <path> before file must parse");
        assert!(positional_fs.policy.check_read("/sandbox/in.json").is_ok());
        assert!(
            positional_fs
                .policy
                .check_write("/sandbox/out.json")
                .is_ok()
        );
        assert!(positional_fs.policy.check_read("/etc/passwd").is_err());

        let traversal =
            parse_run_args(&["app.gift".to_string(), "--allow-fs=../escape".to_string()])
                .expect_err("path traversal in --allow-fs must fail closed");
        match traversal {
            RunArgError::Usage(msg) => assert!(
                msg.contains(ERR_E_SEC_INVALID_CAPABILITY_FLAG),
                "expected {ERR_E_SEC_INVALID_CAPABILITY_FLAG}, got: {msg}"
            ),
            RunArgError::Help => panic!("unexpected Help error"),
        }
    }

    #[test]
    fn build_target_kind_emits_nostd_without_main_rs_for_embedded_and_wasm() {
        let tmp =
            std::env::temp_dir().join(format!("gift_cli_build_target_kind_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create temp dir");

        let lib_gift = tmp.join("lib.gift");
        std::fs::write(
            &lib_gift,
            "unit PwmUs\n\nfn clamp_pwm(x: Int) -> Int {\n  when x < 1000 {\n    1000\n  } else when x > 2000 {\n    2000\n  } else {\n    x\n  }\n}\n",
        )
        .expect("write lib.gift");

        for (target_flag, expected_kind) in [
            ("embedded", BuildTargetKind::NoStdEmbedded),
            ("wasm", BuildTargetKind::NoStdWasm),
        ] {
            assert_eq!(
                BuildTargetKind::parse(target_flag).expect("parse target"),
                expected_kind
            );
            let out_dir = tmp.join(format!("out_{target_flag}"));
            let exit = handle_build(&[
                lib_gift.display().to_string(),
                "--out".to_string(),
                out_dir.display().to_string(),
                "--target".to_string(),
                target_flag.to_string(),
            ]);
            assert_eq!(exit, ExitCode::SUCCESS);

            let lib_rs = std::fs::read_to_string(out_dir.join(FILE_SRC_LIB_RS))
                .expect("src/lib.rs must be emitted");
            assert!(
                lib_rs.starts_with(ATTR_NO_STD),
                "{target_flag} must start with `#![no_std]`, got:\n{lib_rs}"
            );
            assert!(
                !lib_rs.contains("std::"),
                "{target_flag} must not contain `std::`, got:\n{lib_rs}"
            );
            assert!(
                !out_dir.join(FILE_SRC_MAIN_RS).exists(),
                "{target_flag} must NOT emit src/main.rs"
            );
            let cargo_toml = std::fs::read_to_string(out_dir.join(MANIFEST_CARGO_TOML))
                .expect("Cargo.toml must be emitted");
            assert!(
                !cargo_toml.contains("[[bin]]"),
                "{target_flag} Cargo.toml must not declare [[bin]]"
            );
        }

        let std_lib_out = tmp.join("out_std_lib");
        assert_eq!(
            handle_build(&[
                lib_gift.display().to_string(),
                "--out".to_string(),
                std_lib_out.display().to_string(),
            ]),
            ExitCode::SUCCESS
        );
        assert!(std_lib_out.join(FILE_SRC_LIB_RS).is_file());
        assert!(!std_lib_out.join(FILE_SRC_MAIN_RS).exists());

        let app_gift = tmp.join("main.gift");
        std::fs::write(&app_gift, "fn main() -> Int {\n  42\n}\n").expect("write main.gift");
        let std_bin_out = tmp.join("out_std_bin");
        assert_eq!(
            handle_build(&[
                app_gift.display().to_string(),
                "--out".to_string(),
                std_bin_out.display().to_string(),
            ]),
            ExitCode::SUCCESS
        );
        assert!(std_bin_out.join(FILE_SRC_LIB_RS).is_file());
        assert!(std_bin_out.join(FILE_SRC_MAIN_RS).is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn build_target_inference_uses_explicit_profiles_not_merged_defaults() {
        let app_manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.gift\"\n\n[limits.targets.server]\nptr_bytes = 8\nthread_stack_bytes = 2097152\n",
        )
        .expect("valid server profile");
        assert!(app_manifest.limits.targets.contains_key("embedded_ptr4"));
        assert_eq!(
            infer_build_target_kind(Some(&app_manifest), None, None),
            Ok(BuildTargetKind::StdBin)
        );

        let lib_manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(
            "[package]\nname = \"lib\"\nversion = \"0.1.0\"\nentry = \"src/lib.gift\"\n\n[limits.targets.server]\nptr_bytes = 8\nthread_stack_bytes = 2097152\n",
        )
        .expect("valid library profile");
        assert_eq!(
            infer_build_target_kind(Some(&lib_manifest), None, None),
            Ok(BuildTargetKind::StdLib)
        );

        let embedded_manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(
            "[package]\nname = \"embedded\"\nversion = \"0.1.0\"\nentry = \"src/main.gift\"\n\n[limits.targets.embedded]\nptr_bytes = 4\nthread_stack_bytes = 4096\nmax_heap_bytes = 0\n",
        )
        .expect("valid embedded profile");
        assert_eq!(
            infer_build_target_kind(Some(&embedded_manifest), None, None),
            Ok(BuildTargetKind::NoStdEmbedded)
        );

        let wasm_manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(
            "[package]\nname = \"wasm\"\nversion = \"0.1.0\"\nentry = \"src/main.gift\"\n\n[limits.targets.wasm32]\nptr_bytes = 4\nthread_stack_bytes = 1048576\nmax_heap_bytes = 67108864\n",
        )
        .expect("valid Wasm profile");
        assert_eq!(
            infer_build_target_kind(Some(&wasm_manifest), None, None),
            Ok(BuildTargetKind::NoStdWasm)
        );
    }

    #[test]
    fn build_target_inference_rejects_conflicting_explicit_profiles() {
        let manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(
            "[package]\nname = \"multi\"\nversion = \"0.1.0\"\nentry = \"src/main.gift\"\n\n[limits.targets.server]\nptr_bytes = 8\nthread_stack_bytes = 2097152\n\n[limits.targets.embedded]\nptr_bytes = 4\nthread_stack_bytes = 4096\nmax_heap_bytes = 0\n",
        )
        .expect("valid multi-profile manifest");
        let error = infer_build_target_kind(Some(&manifest), None, None)
            .expect_err("native and no-std profiles require an explicit target selection");
        assert!(error.starts_with("E-BUILD-TARGET-AMBIGUOUS:"));
    }
}
