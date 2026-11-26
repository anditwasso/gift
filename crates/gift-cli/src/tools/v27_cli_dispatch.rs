// @spec(SPEC-M5)
#![forbid(unsafe_code)]


use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;


use crate::migrate_v24::migrate_source_v23_to_v24;
use crate::ssot_sync_v27::{SsotSyncConfig, SyncMode, run_ssot_sync};
use gift_v1_frontend::v27_unified_lexer;


pub fn try_dispatch_v27_subcommand(args: &[String]) -> Option<i32> {
    let (cmd, rest) = args.split_first()?;
    match cmd.as_str() {
        "v27-lex" => Some(cmd_v27_lex(rest)),
        "migrate-v24" => Some(cmd_migrate_v24(rest)),
        "ssot-v27" => Some(cmd_ssot_v27(rest)),
        "verify-wall2" => Some(cmd_verify_wall2(rest)),
        "v27-help" => Some(cmd_v27_help()),
        _ => None,
    }
}


fn cmd_v27_lex(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: giftc v27-lex <file.gift> | --inline <source>");
        return 2;
    }


    let source = if args[0] == "--inline" {
        if args.len() < 2 {
            eprintln!("v27-lex: missing source string after --inline");
            return 2;
        }
        args[1..].join(" ")
    } else {
        let path = Path::new(&args[0]);
        match fs::read_to_string(path) {
            Ok(content) => content,
            Err(err) => {
                eprintln!("v27-lex: failed to read `{}`: {err}", path.display());
                return 2;
            }
        }
    };


    let output = v27_unified_lexer::lex(&source);
    println!(
        "v27-lex: tokens={}, diagnostics={}",
        output.tokens.len(),
        output.diagnostics.len()
    );


    if !output.diagnostics.is_empty() {
        for diag in &output.diagnostics {
            eprintln!("  {diag:?}");
        }
        return 1;
    }


    0
}


fn cmd_migrate_v24(args: &[String]) -> i32 {
    let mut dry_run = false;
    let mut target_path: Option<PathBuf> = None;


    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            flag if flag.starts_with('-') => {
                eprintln!("migrate-v24: unknown option `{flag}`");
                return 2;
            }
            path => {
                if target_path.is_some() {
                    eprintln!("migrate-v24: expected a single file path, got extra `{path}`");
                    return 2;
                }
                target_path = Some(PathBuf::from(path));
            }
        }
    }


    let Some(path) = target_path else {
        eprintln!("usage: giftc migrate-v24 [--dry-run] <file.gift>");
        return 2;
    };


    let source = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("migrate-v24: failed to read `{}`: {err}", path.display());
            return 2;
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
        return 0;
    }


    if changed {
        if let Err(err) = fs::write(&path, &migrated) {
            eprintln!("migrate-v24: failed to write `{}`: {err}", path.display());
            return 2;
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


    0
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
            return 2;
        }
    };


    match run_ssot_sync(&config) {
        Ok(report) => {
            println!("ssot-v27 ok: {report:?}");
            0
        }
        Err(err) => {
            eprintln!("ssot-v27 failed: {err}");
            1
        }
    }
}


fn cmd_verify_wall2(args: &[String]) -> i32 {
    let mut strict = false;
    let mut forward_args: Vec<&str> = Vec::new();


    for arg in args {
        match arg.as_str() {
            "--strict" => strict = true,
            other => {
                if !other.starts_with('-') && !Path::new(other).exists() {
                    eprintln!("verify-wall2: target path does not exist: `{other}`");
                    return 2;
                }
                forward_args.push(other);
            }
        }
    }


    let mut command = Command::new("gift-verifier");
    if strict {
        command.arg("--strict");
    }
    command.args(&forward_args);


    match command.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!("verify-wall2: failed to invoke `gift-verifier`: {err}");
            127
        }
    }
}


fn cmd_v27_help() -> i32 {
    println!(
        "\
Gift CLI v2.7 Subcommands (SPEC-M5):
  v27-lex <file.gift> | --inline <src>   Lex source with v2.7 unified lexer
  migrate-v24 [--dry-run] <file.gift>    Migrate v2.3 source to v2.4
  ssot-v27 [--verify|--write] [root]     Verify or synchronize v2.7 SSOT
  verify-wall2 [--strict] [targets...]   Run standalone `gift-verifier` (Wall 2)
  v27-help                               Show this help message"
    );
    0
}


#[cfg(test)]
mod tests {
    use super::*;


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
    fn test_v27_lex_inline_and_missing_arg_in_memory() {
        assert_eq!(
            try_dispatch_v27_subcommand(&to_args(&["v27-lex"])),
            Some(2)
        );
        let lexed = v27_unified_lexer::lex("let amount = 100;");
        assert!(!lexed.tokens.is_empty());
        let code = try_dispatch_v27_subcommand(&to_args(&[
            "v27-lex",
            "--inline",
            "let amount = 100;",
        ]));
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
}