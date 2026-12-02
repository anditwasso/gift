// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `giftc` CLI optimizer, inspect, diagnostics, and verification.

use super::{CliAction, Subcommand, compile_frontend, dispatch, parse_args, verify_module};
use crate::build_targets::inspect_module;
use crate::build_targets::run_supreme_opt_pipeline;
#[cfg(feature = "industrial-cli")]
use crate::render::{GiftcClapMeta, render_clap_help, render_miette_diagnostic};
use gift_ir::opt::optimize_module;
use gift_runtime::UpqVm;

const SMOKE_42: &str = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|&s| s.to_owned()).collect()
}

#[test]
fn optimizer_preserves_vm_semantics() {
    let mut front = compile_frontend("opt_smoke.gift", SMOKE_42).expect("frontend succeeds");
    assert!(optimize_module(&mut front.module).folded_constants >= 1);
    assert_eq!(
        UpqVm::new()
            .run_module(&front.module)
            .expect("vm succeeds")
            .exit_value,
        42
    );
}

#[test]
fn inspect_subcommand_parses_routes_and_reports() {
    assert_eq!(Subcommand::from_str("inspect"), Some(Subcommand::Inspect));
    let parsed = parse_args(["inspect", "--flag"]).expect("valid inspect subcommand");
    assert_eq!(
        parsed,
        CliAction::Run {
            cmd: Subcommand::Inspect,
            rest: args(&["--flag"])
        }
    );
    assert!(
        dispatch(parsed)
            .expect("inspect dispatch succeeds")
            .contains("inspect")
    );

    let mut front = compile_frontend("inspect_opt.gift", SMOKE_42).expect("frontend succeeds");
    let opt = run_supreme_opt_pipeline(&mut front.module);
    for k in [
        "ipo_inlined=",
        "sccp=",
        "gvn=",
        "egraph_rewrites=",
        "gcm_hoisted=",
        "slp_packs=",
        "folded=",
        "dce=",
    ] {
        assert!(opt.contains(k), "opt pipeline report missing `{k}`: {opt}");
    }

    let report = inspect_module("inspect_smoke.gift", SMOKE_42).expect("inspect succeeds");
    for s in [
        "giftc inspect OK:",
        "UpqNode(s)",
        "gcm_hoisted=",
        "slp_packs=",
        "George-Appel IRC:",
        "Pettis-Hansen Layout:",
        "Compiler-derived ranges (Wall 1):",
        "PersistedCps:",
    ] {
        assert!(report.contains(s), "inspect report missing `{s}`: {report}");
    }
}

#[cfg(feature = "industrial-cli")]
#[test]
fn clap_command_factory_builds_valid_cli_schema() {
    use super::{SUBCOMMANDS, VERSION};
    use clap::CommandFactory as _;

    let mut cmd = GiftcClapMeta::command();
    assert_eq!(cmd.get_name(), "giftc");
    assert_eq!(cmd.get_version(), Some(VERSION));
    let sub_names: Vec<&str> = cmd.get_subcommands().map(clap::Command::get_name).collect();
    for &(name, _) in SUBCOMMANDS {
        assert!(
            sub_names.contains(&name),
            "clap schema missing subcommand `{name}`"
        );
    }
    let help = cmd.render_help().to_string();
    for expected in ["giftc", "check", "compat-check", "inspect"] {
        assert!(
            help.contains(expected),
            "clap help missing `{expected}`: {help}"
        );
    }
    assert!(render_clap_help().contains("Gift language compiler"));
    cmd.debug_assert();
}

#[cfg(feature = "industrial-cli")]
#[test]
fn miette_renders_graphical_source_span_diagnostic() {
    use render_miette_diagnostic;

    let src = "fn main() -> I64 {\n  bind x = unknown_var\n  x\n}\n";
    let start = src.find("unknown_var").expect("span anchor present");
    let rendered = render_miette_diagnostic(
        "demo.gift",
        src,
        start,
        "unknown_var".len(),
        "E-TYP-UNBOUND",
        "unbound identifier `unknown_var`",
    );
    for expected in [
        "E-TYP-UNBOUND",
        "demo.gift",
        "unbound identifier `unknown_var`",
        "unknown_var",
    ] {
        assert!(
            rendered.contains(expected),
            "miette output missing `{expected}`: {rendered}"
        );
    }

    let clamped = render_miette_diagnostic(
        "empty.gift",
        "",
        999,
        50,
        "E-SYN-EOF",
        "unexpected end of input",
    );
    assert!(clamped.contains("E-SYN-EOF") && clamped.contains("unexpected end of input"));
}

#[test]
fn verify_module_produces_distinct_vc_sha256_for_distinct_programs() {
    let src_a = "fn alpha() -> I64 { 1 }\n";
    let src_b = "fn beta(x: I64) -> I64 { x + 2 }\n";
    let fa = compile_frontend("alpha.gift", src_a).expect("alpha frontend");
    let fb = compile_frontend("beta.gift", src_b).expect("beta frontend");
    let va = verify_module(&fa.module, src_a.as_bytes(), None).expect("verify alpha");
    let vb = verify_module(&fb.module, src_b.as_bytes(), None).expect("verify beta");
    assert_ne!(va.certificate.vc_sha256, vb.certificate.vc_sha256);
}
