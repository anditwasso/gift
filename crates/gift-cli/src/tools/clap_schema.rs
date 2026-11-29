// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! Builder-API `clap` schema for the `giftc` 2-tier CLI.
//!
//! Uses `clap::Command` and `clap::Arg` builder APIs directly without the
//! `derive` feature, modeling both the 12 everyday top-level commands and the
//! 4 specialist namespaces (`pkg`, `ops`, `graph`, `dev`).

use clap::{Arg, ArgAction, Command};
use std::collections::BTreeSet;

const GIFTC_BIN_NAME: &str = "giftc";
const GIFTC_SCHEMA_VERSION: &str = "0.1.0";

const EVERYDAY_COMMANDS: [&str; 12] = [
    "new", "init", "check", "run", "build", "test", "watch", "repl", "debug", "fmt", "doc", "lsp",
];

const PKG_SUBCOMMANDS: [&str; 1] = ["resolve"];

const OPS_SUBCOMMANDS: [&str; 19] = [
    "verify",
    "doctor",
    "repro",
    "audit",
    "dst",
    "dst-1000",
    "smt-verify",
    "smt-check",
    "replay",
    "remap-trace",
    "feedback-ingest",
    "spec-trace",
    "evidence-gate",
    "mutation-gate",
    "compose-root",
    "emit-targets",
    "multitarget",
    "eject-workspace",
    "sync-upstream",
];

const GRAPH_SUBCOMMANDS: [&str; 7] = [
    "project",
    "p1-atlas",
    "docs-sync",
    "bindgen",
    "ai-skeleton",
    "explain",
    "spec-trace",
];

const DEV_SUBCOMMANDS: [&str; 20] = [
    "spine",
    "fuzz",
    "hygiene",
    "self-host",
    "perf",
    "nostd-check",
    "cross-crate",
    "bitwidth",
    "pareto",
    "lsp",
    "migrate",
    "eval-50",
    "p1-canonical",
    "lift",
    "lift-repo",
    "compare-repo",
    "holes-triage",
    "dev-fast",
    "test-doc",
    "fix-edition",
];

fn trailing_args_arg() -> Arg {
    Arg::new("args")
        .num_args(0..)
        .trailing_var_arg(true)
        .allow_hyphen_values(true)
        .help("Subcommand arguments and flags")
}

fn json_flag_arg() -> Arg {
    Arg::new("json")
        .long("json")
        .action(ArgAction::SetTrue)
        .help("Emit structured JSON envelope")
}

fn build_everyday_subcommand(name: &'static str) -> Command {
    let base = Command::new(name).about(format!("Gift everyday `{name}` command"));
    match name {
        "new" => base
            .arg(Arg::new("name").required(true).help("New project name"))
            .arg(Arg::new("template").long("template").num_args(1)),
        "init" => base.arg(Arg::new("template").long("template").num_args(1)),
        "check" => base
            .arg(Arg::new("file").required(true).help("Gift source file"))
            .arg(json_flag_arg())
            .arg(
                Arg::new("llm-compact")
                    .long("llm-compact")
                    .action(ArgAction::SetTrue),
            ),
        "run" => base
            .arg(Arg::new("file").required(true).help("Gift source file"))
            .arg(Arg::new("fuel").long("fuel").num_args(1))
            .arg(trailing_args_arg()),
        "build" => base
            .arg(Arg::new("file").required(true).help("Gift source file"))
            .arg(Arg::new("out").long("out").short('o').num_args(1)),
        "test" => base
            .arg(Arg::new("file").required(true).help("Gift source file"))
            .arg(Arg::new("seeds").long("seeds").num_args(1)),
        "watch" => base
            .arg(Arg::new("dir").num_args(0..=1))
            .arg(Arg::new("once").long("once").action(ArgAction::SetTrue))
            .arg(json_flag_arg()),
        "repl" => base
            .arg(Arg::new("fuel").long("fuel").num_args(1))
            .arg(Arg::new("seed").long("seed").num_args(1)),
        "fmt" => base
            .arg(Arg::new("file").required(true).help("Gift source file"))
            .arg(Arg::new("check").long("check").action(ArgAction::SetTrue)),
        "doc" => base
            .arg(Arg::new("file").required(true).help("Gift source file"))
            .arg(Arg::new("out").long("out").short('o').num_args(1)),
        _ => base.arg(trailing_args_arg()),
    }
}

fn build_namespace_command(
    namespace: &'static str,
    about: &'static str,
    subcommands: &[&'static str],
) -> Command {
    let mut cmd = Command::new(namespace)
        .about(about)
        .subcommand_required(false);
    for &sub in subcommands {
        cmd = cmd.subcommand(
            Command::new(sub)
                .about(format!("`{GIFTC_BIN_NAME} {namespace} {sub}`"))
                .arg(trailing_args_arg()),
        );
    }
    cmd
}

/// Constructs the complete 2-tier `clap::Command` schema for `giftc`.
pub fn build_giftc_command() -> Command {
    let mut cmd = Command::new(GIFTC_BIN_NAME)
        .version(GIFTC_SCHEMA_VERSION)
        .about("Unified Gift compiler, verifier, package solver, and LSP CLI")
        .arg(
            Arg::new("help-all")
                .long("help-all")
                .action(ArgAction::SetTrue)
                .help("Print all subcommands and legacy aliases"),
        )
        .arg(
            Arg::new("cli-schema")
                .long("cli-schema")
                .action(ArgAction::SetTrue)
                .help("Print deterministic 2-tier clap schema manifest"),
        );

    for name in EVERYDAY_COMMANDS {
        cmd = cmd.subcommand(build_everyday_subcommand(name));
    }

    cmd = cmd
        .subcommand(build_namespace_command(
            "pkg",
            "Package lockfile, PubGrub resolution & sandbox",
            &PKG_SUBCOMMANDS,
        ))
        .subcommand(build_namespace_command(
            "ops",
            "Verification, audit, DST, replay & release gates",
            &OPS_SUBCOMMANDS,
        ))
        .subcommand(build_namespace_command(
            "graph",
            "Architecture graphs, atlas, docs-sync & SDK bindgen",
            &GRAPH_SUBCOMMANDS,
        ))
        .subcommand(build_namespace_command(
            "dev",
            "Compiler spine, fuzzers, lifters, LSP & migration",
            &DEV_SUBCOMMANDS,
        ));

    cmd
}

/// Validates a `giftc` CLI argument slice against the 2-tier `clap` schema and
/// returns the resolved subcommand path (for example `["ops", "evidence-gate"]`).
pub fn validate_invocation(args: &[&str]) -> Result<Vec<String>, String> {
    let cmd = build_giftc_command().no_binary_name(true);
    let matches = cmd
        .try_get_matches_from(args.iter().copied())
        .map_err(|err| err.to_string())?;
    let mut path = Vec::new();
    let mut cursor = &matches;
    while let Some((name, sub_matches)) = cursor.subcommand() {
        path.push(name.to_string());
        cursor = sub_matches;
    }
    Ok(path)
}

/// Renders a deterministic sorted manifest of all 2-tier command paths from the `clap::Command` tree.
pub fn render_subcommand_completion_manifest() -> Vec<String> {
    let root = build_giftc_command();
    let mut entries = BTreeSet::new();
    for sub in root.get_subcommands() {
        let top = sub.get_name();
        let nested: Vec<&str> = sub.get_subcommands().map(Command::get_name).collect();
        if nested.is_empty() {
            entries.insert(top.to_string());
        } else {
            entries.insert(top.to_string());
            for child in nested {
                entries.insert(format!("{top} {child}"));
            }
        }
    }
    entries.into_iter().collect()
}

/// Verifies that the 2-tier `clap::Command` schema defines all 12 everyday commands
/// and 4 specialist namespaces without duplicate command names.
pub fn verify_schema_consistency() -> bool {
    let root = build_giftc_command();
    let mut top_names = BTreeSet::new();
    for sub in root.get_subcommands() {
        if !top_names.insert(sub.get_name().to_string()) {
            return false;
        }
        let mut child_names = BTreeSet::new();
        for child in sub.get_subcommands() {
            if !child_names.insert(child.get_name().to_string()) {
                return false;
            }
        }
    }
    let has_all_everyday = EVERYDAY_COMMANDS
        .iter()
        .all(|name| top_names.contains(*name));
    let has_all_namespaces = ["pkg", "ops", "graph", "dev"]
        .iter()
        .all(|ns| top_names.contains(*ns));
    has_all_everyday && has_all_namespaces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clap_schema_passes_debug_assert_and_tier_counts() {
        let cmd = build_giftc_command();
        cmd.debug_assert();
        assert!(verify_schema_consistency());
    }

    #[test]
    fn clap_schema_validates_everyday_and_specialist_paths() {
        let check_path =
            validate_invocation(&["check", "main.gift", "--json"]).expect("check invocation");
        assert_eq!(check_path, vec!["check".to_string()]);

        let ops_path = validate_invocation(&["ops", "evidence-gate", "app.gift", "--json"])
            .expect("ops evidence-gate invocation");
        assert_eq!(
            ops_path,
            vec!["ops".to_string(), "evidence-gate".to_string()]
        );

        let pkg_path =
            validate_invocation(&["pkg", "resolve", "--demo"]).expect("pkg resolve invocation");
        assert_eq!(pkg_path, vec!["pkg".to_string(), "resolve".to_string()]);

        assert!(validate_invocation(&["nonexistent-subcommand"]).is_err());
    }

    #[test]
    fn completion_manifest_is_sorted_and_complete() {
        let manifest = render_subcommand_completion_manifest();
        assert!(manifest.contains(&"check".to_string()));
        assert!(manifest.contains(&"pkg resolve".to_string()));
        assert!(manifest.contains(&"ops evidence-gate".to_string()));
        assert!(manifest.contains(&"graph p1-atlas".to_string()));
        assert!(manifest.contains(&"dev spine".to_string()));

        let mut sorted = manifest.clone();
        sorted.sort();
        assert_eq!(manifest, sorted);
    }
}
