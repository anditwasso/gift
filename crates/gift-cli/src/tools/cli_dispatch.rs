// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cli_envelope::GiftExitCode;
use crate::cmd::projection_replay_cmds::{
    cmd_compose_root, cmd_emit_targets, cmd_p1_atlas, cmd_replay,
};
use crate::cmd::verify_pkg_cmds::{
    cmd_dst_1000, cmd_eval_50, cmd_p1_canonical, cmd_pkg_resolve, cmd_smt_verify,
};
use crate::migrate_v24::migrate_source_v23_to_v24;
use crate::server::run_stdio_lsp_loop;
use crate::ssot_sync_v27::{SsotSyncConfig, SyncMode, run_ssot_sync};
use gift_v1_frontend::spine_driver::{
    spine_p1_build_source, spine_p1_check_source, spine_p1_run_source,
};
use gift_v1_frontend::unified_lexer;

pub const V27_SUBCOMMANDS: &[&str] = &[
    "v27-lex",
    "migrate-v24",
    "ssot-v27",
    "verify-wall2",
    "v27-help",
    "p1-check",
    "p1-build",
    "p1-run",
    "lsp-stdio",
    "smt-verify",
    "pkg-resolve",
    "dst-1000",
    "eval-50",
    "p1-canonical",
    "compose-root",
    "emit-targets",
    "replay",
    "p1-atlas",
];

pub const V27_HELP_TEXT: &str = "\
Gift CLI v2.7 Subcommands (SPEC-M5):
  v27-lex <file.gift> | --inline <src>   Lex source with v2.7 unified lexer
  migrate-v24 [--dry-run] <file.gift>    Migrate v2.3 source to v2.4
  ssot-v27 [--verify|--write] [root]     Verify or synchronize v2.7 SSOT
  verify-wall2 --rust0 <file.rs> [--cert <f>] [--gift-src <f>] [--bin <f>] [--strict] [--forbid-heap-alloc] [--max-stack <B>]
                                         Run standalone `gift-verifier` (Wall 2)
  p1-check <file.gift> | --inline <src>  Run P-1 single-spine check (Stages 1-5)
  p1-build <file.gift> [--out <rs>] | --inline <src>
                                         Build P-1 source to Rust-0 (Stages 1-6A)
  p1-run <file.gift> | --inline <src>    Run P-1 source on spine VM (Stages 1-6B)
  lsp-stdio                              Start P-1 JSON-RPC 2.0 stdio LSP loop
  smt-verify [options...]                Run SMT/Alethe-to-GFC1 Wall 2 verification
  pkg-resolve [options...]               Run zero-RCE PubGrub/MVS package resolver
  dst-1000 [options...]                  Run 1000-seed deterministic simulation harness
  eval-50 [options...]                   Run Eval-50 closed-loop benchmark suite
  p1-canonical [options...]              Check/format source with P-1 canonical frontend
  compose-root [<gift.toml>] [--out <d>] Validate gift.toml & emit .gift-build Cargo.toml + host_bind.rs
  emit-targets <file.gift> [--out <dir>] Emit #![no_std], Wasm .wit & TS/Py/Go SDKs in one pass
  replay <trace.gftrec01> [options...]   Deterministically rewind & replay GFTREC01 production trace
  p1-atlas <file.gift> [--out <dir>]     Project P-1 source into 24 engineering diagrams & HTML Atlas
  v27-help                               Show this help message";

pub fn try_dispatch_v27_subcommand(args: &[String]) -> Option<i32> {
    let (cmd, rest) = args.split_first()?;
    match cmd.as_str() {
        "v27-lex" => Some(cmd_v27_lex(rest)),
        "migrate-v24" => Some(cmd_migrate_v24(rest)),
        "ssot-v27" => Some(cmd_ssot_v27(rest)),
        "verify-wall2" => Some(cmd_verify_wall2(rest)),
        "v27-help" => Some(cmd_v27_help()),
        "p1-check" => Some(cmd_p1_check(rest)),
        "p1-build" => Some(cmd_p1_build(rest)),
        "p1-run" => Some(cmd_p1_run(rest)),
        "lsp-stdio" => Some(cmd_lsp_stdio(rest)),
        "smt-verify" => Some(cmd_smt_verify(rest)),
        "pkg-resolve" => Some(cmd_pkg_resolve(rest)),
        "dst-1000" => Some(cmd_dst_1000(rest)),
        "eval-50" => Some(cmd_eval_50(rest)),
        "p1-canonical" => Some(cmd_p1_canonical(rest)),
        "compose-root" => Some(cmd_compose_root(rest)),
        "emit-targets" => Some(cmd_emit_targets(rest)),
        "replay" => Some(cmd_replay(rest)),
        "p1-atlas" => Some(cmd_p1_atlas(rest)),
        _ => None,
    }
}

fn sanitize_p1_module_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("p1_module");
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        out.insert_str(0, "gift_");
    }
    out
}

fn read_p1_source_arg(cmd_name: &str, args: &[String]) -> Result<(String, String), i32> {
    let Some((first, rest)) = args.split_first() else {
        eprintln!("usage: giftc {cmd_name} <file.gift> | --inline <source>");
        return Err(GiftExitCode::UsageOrIo.as_i32());
    };

    if first == "--inline" {
        if rest.is_empty() {
            eprintln!("{cmd_name}: missing source string after --inline");
            return Err(GiftExitCode::UsageOrIo.as_i32());
        }
        return Ok(("inline_p1".to_string(), rest.join(" ")));
    }

    let path = Path::new(first);
    let module_name = sanitize_p1_module_name(path);

    match fs::read_to_string(path) {
        Ok(content) => Ok((module_name, content)),
        Err(err) => {
            eprintln!("{cmd_name}: failed to read `{}`: {err}", path.display());
            Err(GiftExitCode::UsageOrIo.as_i32())
        }
    }
}

fn cmd_p1_check(args: &[String]) -> i32 {
    let (module_name, source) = match read_p1_source_arg("p1-check", args) {
        Ok(pair) => pair,
        Err(code) => return code,
    };

    match spine_p1_check_source(&module_name, &source) {
        Ok(report) => {
            println!(
                "p1-check ok: module={}, types={}, fns={}, units={}, stack_bytes={}, wall2_tag={}",
                module_name,
                report.hir_types,
                report.hir_fns,
                report.hir_units,
                report.mir_stack_bytes,
                report.wall2_tag
            );
            GiftExitCode::Ok.as_i32()
        }
        Err(diags) => {
            for diag in diags {
                eprintln!("p1-check error: {diag}");
            }
            GiftExitCode::Failure.as_i32()
        }
    }
}

fn cmd_p1_build(args: &[String]) -> i32 {
    let Some((first, rest)) = args.split_first() else {
        eprintln!("usage: giftc p1-build <file.gift> [--out <out.rs>] | --inline <source>");
        return GiftExitCode::UsageOrIo.as_i32();
    };

    let (module_name, source, out_path) = if first == "--inline" {
        if rest.is_empty() {
            eprintln!("p1-build: missing source string after --inline");
            return GiftExitCode::UsageOrIo.as_i32();
        }
        ("inline_p1".to_string(), rest.join(" "), None)
    } else {
        let mut input_path: Option<PathBuf> = None;
        let mut out_file: Option<PathBuf> = None;
        let mut idx = 0;
        while let Some(arg) = args.get(idx) {
            match arg.as_str() {
                "--out" | "-o" => {
                    let Some(next_arg) = args.get(idx + 1) else {
                        eprintln!("p1-build: missing output path after `{arg}`");
                        return GiftExitCode::UsageOrIo.as_i32();
                    };
                    out_file = Some(PathBuf::from(next_arg));
                    idx += 2;
                }
                flag if flag.starts_with('-') => {
                    eprintln!("p1-build: unknown option `{flag}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                path_arg => {
                    if input_path.is_some() {
                        eprintln!("p1-build: expected a single input file, got extra `{path_arg}`");
                        return GiftExitCode::UsageOrIo.as_i32();
                    }
                    input_path = Some(PathBuf::from(path_arg));
                    idx += 1;
                }
            }
        }
        let Some(path) = input_path else {
            eprintln!("usage: giftc p1-build <file.gift> [--out <out.rs>] | --inline <source>");
            return GiftExitCode::UsageOrIo.as_i32();
        };
        let module_name = sanitize_p1_module_name(&path);
        let content = match fs::read_to_string(&path) {
            Ok(src) => src,
            Err(err) => {
                eprintln!("p1-build: failed to read `{}`: {err}", path.display());
                return GiftExitCode::UsageOrIo.as_i32();
            }
        };
        (module_name, content, out_file)
    };

    match spine_p1_build_source(&module_name, &source) {
        Ok((report, rust0_source)) => {
            if let Some(target) = out_path
                && let Err(err) = fs::write(&target, &rust0_source)
            {
                eprintln!("p1-build: failed to write `{}`: {err}", target.display());
                return GiftExitCode::UsageOrIo.as_i32();
            }
            println!(
                "p1-build ok: module={}, types={}, fns={}, units={}, stack_bytes={}, rust0_bytes={}, wall2_tag={}",
                module_name,
                report.hir_types,
                report.hir_fns,
                report.hir_units,
                report.mir_stack_bytes,
                report.rust0_bytes,
                report.wall2_tag
            );
            GiftExitCode::Ok.as_i32()
        }
        Err(diags) => {
            for diag in diags {
                eprintln!("p1-build error: {diag}");
            }
            GiftExitCode::Failure.as_i32()
        }
    }
}

fn cmd_p1_run(args: &[String]) -> i32 {
    let (module_name, source) = match read_p1_source_arg("p1-run", args) {
        Ok(pair) => pair,
        Err(code) => return code,
    };

    match spine_p1_run_source(&module_name, &source) {
        Ok(report) if report.vm_steps == 0 => {
            eprintln!("p1-run: source does not declare a runnable `main`");
            GiftExitCode::Failure.as_i32()
        }
        Ok(report) => {
            println!(
                "p1-run ok: module={}, types={}, fns={}, units={}, stack_bytes={}, rust0_bytes={}, vm_steps={}, wall2_tag={}",
                module_name,
                report.hir_types,
                report.hir_fns,
                report.hir_units,
                report.mir_stack_bytes,
                report.rust0_bytes,
                report.vm_steps,
                report.wall2_tag
            );
            GiftExitCode::Ok.as_i32()
        }
        Err(diags) => {
            for diag in diags {
                eprintln!("p1-run error: {diag}");
            }
            GiftExitCode::Failure.as_i32()
        }
    }
}

fn cmd_lsp_stdio(args: &[String]) -> i32 {
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        println!("usage: giftc lsp-stdio  # Run P-1 JSON-RPC 2.0 Content-Length stdio LSP server");
        return GiftExitCode::Ok.as_i32();
    }
    if !args.is_empty() {
        eprintln!("lsp-stdio: unexpected arguments");
        return GiftExitCode::UsageOrIo.as_i32();
    }

    match run_stdio_lsp_loop() {
        Ok(()) => GiftExitCode::Ok.as_i32(),
        Err(err) => {
            eprintln!("lsp-stdio failed: {err}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

fn cmd_v27_lex(args: &[String]) -> i32 {
    let Some((first, rest)) = args.split_first() else {
        eprintln!("usage: giftc v27-lex <file.gift> | --inline <source>");
        return GiftExitCode::UsageOrIo.as_i32();
    };

    let source = if first == "--inline" {
        if rest.is_empty() {
            eprintln!("v27-lex: missing source string after --inline");
            return GiftExitCode::UsageOrIo.as_i32();
        }
        rest.join(" ")
    } else {
        let path = Path::new(first);
        match fs::read_to_string(path) {
            Ok(content) => content,
            Err(err) => {
                eprintln!("v27-lex: failed to read `{}`: {err}", path.display());
                return GiftExitCode::UsageOrIo.as_i32();
            }
        }
    };

    let output = unified_lexer::lex(&source);
    println!(
        "v27-lex: tokens={}, diagnostics={}",
        output.tokens.len(),
        output.diagnostics.len()
    );

    if !output.diagnostics.is_empty() {
        for diag in &output.diagnostics {
            eprintln!("  {diag:?}");
        }
        return GiftExitCode::Failure.as_i32();
    }

    GiftExitCode::Ok.as_i32()
}

fn cmd_migrate_v24(args: &[String]) -> i32 {
    let mut dry_run = false;
    let mut target_path: Option<PathBuf> = None;

    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            flag if flag.starts_with('-') => {
                eprintln!("migrate-v24: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            path => {
                if target_path.is_some() {
                    eprintln!("migrate-v24: expected a single file path, got extra `{path}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                target_path = Some(PathBuf::from(path));
            }
        }
    }

    let Some(path) = target_path else {
        eprintln!("usage: giftc migrate-v24 [--dry-run] <file.gift>");
        return GiftExitCode::UsageOrIo.as_i32();
    };

    let source = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("migrate-v24: failed to read `{}`: {err}", path.display());
            return GiftExitCode::UsageOrIo.as_i32();
        }
    };

    let (migrated, stats) = migrate_source_v23_to_v24(&source);
    let changed = migrated != source;

    if dry_run {
        println!(
            "migrate-v24 (dry-run): path={}, changed={}, stats={stats:?}",
            path.display(),
            changed
        );
        return GiftExitCode::Ok.as_i32();
    }

    if changed {
        if let Err(err) = fs::write(&path, &migrated) {
            eprintln!("migrate-v24: failed to write `{}`: {err}", path.display());
            return GiftExitCode::UsageOrIo.as_i32();
        }
        println!(
            "migrate-v24: updated path={}, stats={stats:?}",
            path.display()
        );
    } else {
        println!(
            "migrate-v24: unchanged path={}, stats={stats:?}",
            path.display()
        );
    }

    GiftExitCode::Ok.as_i32()
}

fn parse_ssot_args(args: &[String]) -> Result<SsotSyncConfig, String> {
    let mut seen_verify = false;
    let mut seen_write = false;
    let mut repo_root: Option<PathBuf> = None;

    for arg in args {
        match arg.as_str() {
            "--verify" => seen_verify = true,
            "--write" => seen_write = true,
            flag if flag.starts_with('-') => {
                return Err(format!("ssot-v27: unknown option `{flag}`"));
            }
            path => {
                if repo_root.is_some() {
                    return Err(format!(
                        "ssot-v27: expected at most one repo root path, got extra `{path}`"
                    ));
                }
                repo_root = Some(PathBuf::from(path));
            }
        }
    }

    if seen_verify && seen_write {
        return Err("ssot-v27: `--verify` and `--write` cannot be used together".to_string());
    }

    let mode = if seen_write {
        SyncMode::WriteProjections
    } else {
        SyncMode::VerifyOnly
    };

    Ok(SsotSyncConfig::default_for(
        repo_root.unwrap_or_else(|| PathBuf::from(".")),
        mode,
    ))
}

fn cmd_ssot_v27(args: &[String]) -> i32 {
    let config = match parse_ssot_args(args) {
        Ok(cfg) => cfg,
        Err(msg) => {
            eprintln!("{msg}");
            eprintln!("usage: giftc ssot-v27 [--verify|--write] [repo_root]");
            return GiftExitCode::UsageOrIo.as_i32();
        }
    };

    match run_ssot_sync(&config) {
        Ok(report) => {
            println!("ssot-v27 ok: {report:?}");
            GiftExitCode::Ok.as_i32()
        }
        Err(err) => {
            eprintln!("ssot-v27 failed: {err}");
            GiftExitCode::Failure.as_i32()
        }
    }
}

fn resolve_gift_verifier_binary() -> PathBuf {
    let bin_name = format!("gift-verifier{}", std::env::consts::EXE_SUFFIX);
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        let sibling = parent.join(&bin_name);
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from(bin_name)
}

fn validate_verifier_path_arg(flag: &str, raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.starts_with('-') || raw.contains('\0') {
        return Err(format!(
            "verify-wall2: invalid path value `{raw}` for `{flag}`"
        ));
    }
    if !Path::new(raw).exists() {
        return Err(format!("verify-wall2: target path does not exist: `{raw}`"));
    }
    Ok(raw.to_owned())
}

fn build_whitelisted_verifier_args(args: &[String]) -> Result<Option<Vec<String>>, String> {
    let mut forward_args: Vec<String> = Vec::new();
    let mut has_rust0 = false;
    let mut idx = 0usize;

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--strict" | "--forbid-heap-alloc" => {
                forward_args.push(arg.clone());
                idx += 1;
            }
            flag @ ("--rust0" | "--cert" | "--gift-src" | "--bin") => {
                let Some(val) = args.get(idx + 1) else {
                    return Err(format!("verify-wall2: missing file path after `{flag}`"));
                };
                let validated = validate_verifier_path_arg(flag, val)?;
                if flag == "--rust0" {
                    if has_rust0 {
                        return Err("verify-wall2: `--rust0` specified more than once".to_string());
                    }
                    has_rust0 = true;
                }
                forward_args.push(flag.to_string());
                forward_args.push(validated);
                idx += 2;
            }
            "--max-stack" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("verify-wall2: missing byte count after `--max-stack`".to_string());
                };
                match val.parse::<usize>() {
                    Ok(bytes) if bytes > 0 => {
                        forward_args.push("--max-stack".to_string());
                        forward_args.push(bytes.to_string());
                    }
                    _ => {
                        return Err(format!(
                            "verify-wall2: invalid `--max-stack` value `{val}` (expected positive integer)"
                        ));
                    }
                }
                idx += 2;
            }
            flag if flag.starts_with('-') => {
                return Err(format!(
                    "verify-wall2: disallowed or unknown option `{flag}`"
                ));
            }
            positional => {
                if has_rust0 {
                    return Err(format!(
                        "verify-wall2: unexpected extra positional argument `{positional}`"
                    ));
                }
                let validated = validate_verifier_path_arg("--rust0", positional)?;
                has_rust0 = true;
                forward_args.push("--rust0".to_string());
                forward_args.push(validated);
                idx += 1;
            }
        }
    }

    if !has_rust0 {
        return Err(
            "verify-wall2: missing required `--rust0 <file.rs>` target argument".to_string(),
        );
    }

    Ok(Some(forward_args))
}

fn cmd_verify_wall2(args: &[String]) -> i32 {
    let forward_args = match build_whitelisted_verifier_args(args) {
        Ok(Some(v)) => v,
        Ok(None) => {
            println!(
                "usage: giftc verify-wall2 --rust0 <file.rs> [--cert <file.gfc1>] [--gift-src <file.gift>] [--bin <artifact>] [--strict] [--forbid-heap-alloc] [--max-stack <bytes>]"
            );
            return GiftExitCode::Ok.as_i32();
        }
        Err(msg) => {
            eprintln!("{msg}");
            return GiftExitCode::UsageOrIo.as_i32();
        }
    };

    let verifier_bin = resolve_gift_verifier_binary();
    let mut command = Command::new(&verifier_bin);
    command.args(&forward_args);

    match command.status() {
        Ok(status) => match status.code() {
            Some(0) => GiftExitCode::Ok.as_i32(),
            Some(2 | 12) => GiftExitCode::UsageOrIo.as_i32(),
            _ => GiftExitCode::Failure.as_i32(),
        },
        Err(err) => {
            eprintln!(
                "verify-wall2: failed to invoke `{}`: {err}",
                verifier_bin.display()
            );
            GiftExitCode::UsageOrIo.as_i32()
        }
    }
}

fn cmd_v27_help() -> i32 {
    println!("{V27_HELP_TEXT}");
    GiftExitCode::Ok.as_i32()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const VALID_P1_INLINE: &str = "\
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
";

    fn to_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn test_dispatch_unknown_and_empty_return_none() {
        assert_eq!(try_dispatch_v27_subcommand(&[]), None);
        assert_eq!(try_dispatch_v27_subcommand(&to_args(&["check"])), None);
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["build", "main.gift"])),
            None
        );
    }

    #[test]
    fn test_dispatch_v27_help_returns_zero() {
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["v27-help"])),
            Some(0)
        );
    }

    #[test]
    fn test_v27_subcommand_list_and_help_coverage() {
        let expected = [
            "v27-lex",
            "migrate-v24",
            "ssot-v27",
            "verify-wall2",
            "v27-help",
            "p1-check",
            "p1-build",
            "p1-run",
            "lsp-stdio",
            "smt-verify",
            "pkg-resolve",
            "dst-1000",
            "eval-50",
            "p1-canonical",
            "compose-root",
            "emit-targets",
            "replay",
            "p1-atlas",
        ];
        assert_eq!(V27_SUBCOMMANDS, expected);

        let unique: BTreeSet<&str> = V27_SUBCOMMANDS.iter().copied().collect();
        assert_eq!(unique.len(), expected.len());

        for subcmd in V27_SUBCOMMANDS {
            assert!(
                V27_HELP_TEXT.contains(subcmd),
                "V27_HELP_TEXT missing subcommand `{subcmd}`"
            );
        }
    }

    #[test]
    fn test_wave_qr_subcommands_dispatch_returns_some() {
        for subcmd in [
            "smt-verify",
            "pkg-resolve",
            "dst-1000",
            "eval-50",
            "p1-canonical",
        ] {
            let result = try_dispatch_v27_subcommand(&to_args(&[subcmd, "--help"]));
            assert!(
                result.is_some(),
                "expected subcommand `{subcmd}` to be dispatched"
            );
        }
    }

    #[test]
    fn test_wave_v_subcommands_dispatch_returns_some() {
        for subcmd in ["compose-root", "emit-targets", "replay", "p1-atlas"] {
            let result = try_dispatch_v27_subcommand(&to_args(&[subcmd, "--help"]));
            assert_eq!(
                result,
                Some(0),
                "expected Wave V subcommand `{subcmd}` --help to return Some(0)"
            );
        }
    }

    #[test]
    fn test_v27_lex_inline_and_missing_arg_in_memory() {
        assert_eq!(try_dispatch_v27_subcommand(&to_args(&["v27-lex"])), Some(2));
        let lexed = unified_lexer::lex("let amount = 100;");
        assert!(!lexed.tokens.is_empty());
        let code =
            try_dispatch_v27_subcommand(&to_args(&["v27-lex", "--inline", "let amount = 100;"]));
        assert!(matches!(code, Some(0) | Some(1)));
    }

    #[test]
    fn test_migrate_v24_in_memory_and_ssot_flag_validation() {
        let (migrated, _stats) = migrate_source_v23_to_v24("fn id(x: Int) -> Int { x }");
        assert!(!migrated.is_empty());

        let conflict = parse_ssot_args(&to_args(&["--verify", "--write"]));
        assert!(conflict.is_err());

        let default_cfg = parse_ssot_args(&[]);
        assert!(default_cfg.is_ok());

        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["ssot-v27", "--verify", "--write"])),
            Some(2)
        );
    }

    #[test]
    fn test_verify_wall2_whitelist_rejects_unknown_flags() {
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["verify-wall2", "--help"])),
            Some(0)
        );
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["verify-wall2"])),
            Some(2)
        );
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["verify-wall2", "--evil-flag"])),
            Some(2)
        );
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["verify-wall2", "--max-stack", "0"])),
            Some(2)
        );
    }

    #[test]
    fn test_p1_check_build_run_and_lsp_stdio_dispatch() {
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-check"])),
            Some(2)
        );
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-build"])),
            Some(2)
        );
        assert_eq!(try_dispatch_v27_subcommand(&to_args(&["p1-run"])), Some(2));
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["lsp-stdio", "--help"])),
            Some(0)
        );

        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-check", "--inline", VALID_P1_INLINE])),
            Some(0)
        );
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-build", "--inline", VALID_P1_INLINE])),
            Some(0)
        );
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-run", "--inline", VALID_P1_INLINE])),
            Some(1)
        );
        let runnable_p1 = "fn main() -> Int {\n    37\n}\n";
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-run", "--inline", runnable_p1])),
            Some(0)
        );

        let bad_p1 = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["p1-check", "--inline", bad_p1])),
            Some(1)
        );
    }
}
