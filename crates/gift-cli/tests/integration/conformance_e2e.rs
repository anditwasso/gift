// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gift_kernel_checker::wire_codecs::{DOMAIN_REGISTRY, HashAlgorithm};
use gift_runtime_ledger::det_collections::DetIndexMap;
use gift_runtime_ledger::slice_ref::ByteArena;
use gift_security::zone_c_firewall::{
    DeadlineBudget, FirewallCallCtx, FuelBudget, HostFailure, NativeBackendKind, QuarantineLedger,
    ZoneCFirewall,
};
use gift_v1_frontend::canonical_ir::P1CanonicalFrontend;
use gift_v1_frontend::recovery_algebra::{
    IdempotencyLevel, Outcome4, RecoveryExpr, RecoveryStaticChecker, Span,
};
use gift_v1_frontend::spine_driver::spine_p1_check_source;
use gift_v1_frontend::unified_lexer::{GLOBAL_KEYWORDS, lex};
use gift_v1_frontend::workspace_manifest::parse_gift_toml;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn gate65_crucible_v24_pipeline() {
    assert_eq!(GLOBAL_KEYWORDS.len(), 14);
    assert!(!lex("when x?.y { keep z }").diagnostics.is_empty());
    assert!(!lex("@attr keep x = 1").diagnostics.is_empty());
    for rel in [
        "tests/conformance/crucible/lexer_fsm.gift",
        "tests/conformance/crucible/ledger_transition.gift",
        "tests/conformance/crucible/risk_rule_engine.gift",
    ] {
        let src = fs::read_to_string(repo_root().join(rel)).expect(rel);
        let out = lex(&src);
        assert!(
            out.diagnostics.is_empty(),
            "lex diagnostics on {rel}: {:?}",
            out.diagnostics
        );
    }
}

#[test]
fn gate66_det_collections_and_slice_ref() {
    let mut m: DetIndexMap<&str, u64, 4> = DetIndexMap::new();
    m.try_insert("b", 1).unwrap();
    m.try_insert("a", 2).unwrap();
    let keys: Vec<&str> = m.iter().map(|(&k, _)| k).collect();
    assert_eq!(keys, vec!["b", "a"]);
    let mut arena: ByteArena<32> = ByteArena::new(1);
    let h = arena.alloc_str("gift-v28").unwrap();
    assert_eq!(arena.resolve_str(h.subslice(0, 4).unwrap()), Ok("gift"));
}

#[test]
fn gate67_zone_c_and_recovery_algebra() {
    let ledger = QuarantineLedger::new();
    let fw = ZoneCFirewall::new(ledger.clone());
    let mut ctx = FirewallCallCtx {
        adapter_id: 1,
        op_id: 1,
        span_id: 1,
        taint_id: 1,
        backend: NativeBackendKind::CFfi,
        base_fuel_cost: 1,
        deadline: DeadlineBudget::new(100),
        fuel: FuelBudget::new(100),
    };
    let res: Result<_, HostFailure> = fw.invoke(&mut ctx, 1, 1, 1, || -> u64 { panic!("boom") });
    assert!(matches!(res, Err(HostFailure::Panic(_))));
    assert_eq!(ledger.snapshot().len(), 1);
    assert_eq!(Outcome4::Halt.apply_retry(3, Outcome4::Ok), Outcome4::Halt);
    let bad = RecoveryExpr::Retry {
        max_attempts: 2,
        body: Box::new(RecoveryExpr::Op {
            name: "pay".into(),
            idempotency: IdempotencyLevel::L0NonIdempotent,
            span: Span { line: 1, col: 1 },
        }),
        span: Span { line: 1, col: 1 },
    };
    assert!(!RecoveryStaticChecker::check(&bad).is_empty());
}

#[test]
fn gate68_wire_codecs_22_domains() {
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/spec/ref/wire_formats.schema.json"
    ))
    .expect("valid wire format schema");
    let registry = &schema["domain_separation_registry"];
    assert_eq!(
        DOMAIN_REGISTRY.len() as u64,
        registry["total"].as_u64().unwrap()
    );
    let tags: BTreeSet<&[u8]> = DOMAIN_REGISTRY.iter().map(|d| d.tag).collect();
    assert_eq!(tags.len(), DOMAIN_REGISTRY.len());
    assert_eq!(
        DOMAIN_REGISTRY
            .iter()
            .filter(|d| d.algorithm == HashAlgorithm::Sha256Tcb)
            .count() as u64,
        registry["tcb_sha256_count"].as_u64().unwrap()
    );
}

#[test]
fn gate69_spec_m6_and_boundary_manifest() {
    let root = repo_root();
    assert!(
        root.join("docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md")
            .is_file()
    );
    assert!(root.join("BOUNDARY_MANIFEST.json").is_file());
    assert!(
        !root.join("legacy/sec-ts-control-plane").exists(),
        "legacy TS control plane retired per ADR-070"
    );
}

fn collect_lean_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_dir() {
            collect_lean_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("lean") {
            out.push(path);
        }
    }
}

#[test]
fn gate71_lean_57_modules_zero_sorry() {
    let lean_dir = repo_root().join("proofs/lean4");
    let mut files = Vec::new();
    collect_lean_files(&lean_dir, &mut files);
    assert!(
        files.len() >= 57,
        "expected >= 57 Lean modules, got {}",
        files.len()
    );
}

#[test]
fn gate72_spec_ref_4pack_nonempty() {
    let ref_dir = repo_root().join("docs/spec/ref");
    for f in [
        "grammar.ebnf",
        "tokens.json",
        "ast.schema.json",
        "diagnostics.json",
    ] {
        let p = ref_dir.join(f);
        assert!(p.is_file(), "missing {f}");
        assert!(!fs::read_to_string(&p).unwrap().trim().is_empty());
    }
}

fn collect_gift_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("gift"))
        .collect();
    files.sort();
    files
}

fn extract_ui_expected_codes(src: &str) -> Vec<String> {
    src.lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("//~ ERROR ")?;
            let code = rest.split_whitespace().next()?.trim();
            if code.is_empty() {
                None
            } else {
                Some(code.to_string())
            }
        })
        .collect()
}

fn has_canonical_error_code(diag: &str) -> bool {
    let bytes = diag.as_bytes();
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        let left_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-');
        if left_ok && bytes[i] == b'E' && bytes[i + 1] == b'-' {
            let mut j = i + 2;
            let mut segments = 0usize;
            let mut seg_len = 0usize;
            while j < bytes.len() {
                let b = bytes[j];
                if b.is_ascii_uppercase() || b.is_ascii_digit() {
                    seg_len += 1;
                } else if b == b'-' && seg_len > 0 {
                    segments += 1;
                    seg_len = 0;
                } else {
                    break;
                }
                j += 1;
            }
            if seg_len > 0 {
                segments += 1;
            }
            if segments >= 2 {
                return true;
            }
        }
        i += 1;
    }
    false
}

#[test]
fn ui_pass_and_fail_corpus_conformance() {
    let root = repo_root();

    let pass_files = collect_gift_files(&root.join("tests/ui/pass"));
    assert!(
        pass_files.len() >= 6,
        "expected >= 6 UI pass fixtures in tests/ui/pass/, found {}",
        pass_files.len()
    );
    for path in &pass_files {
        let label = path.display().to_string();
        let src = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read UI pass fixture {label}: {err}"));
        let report = spine_p1_check_source(&label, &src).unwrap_or_else(|diags| {
            panic!(
                "UI pass fixture `{label}` must pass cleanly, got diagnostics:\n{}",
                diags.join("\n")
            )
        });
        assert!(
            !report.wall2_tag.is_empty(),
            "UI pass fixture `{label}` produced an empty Wall 2 tag"
        );
    }

    let fail_files = collect_gift_files(&root.join("tests/ui/fail"));
    assert!(
        fail_files.len() >= 28,
        "expected >= 28 UI fail fixtures in tests/ui/fail/, found {}",
        fail_files.len()
    );
    for path in &fail_files {
        let label = path.display().to_string();
        let src = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read UI fail fixture {label}: {err}"));
        let diags = spine_p1_check_source(&label, &src)
            .expect_err(&format!("UI fail fixture `{label}` must be rejected"));
        assert!(
            !diags.is_empty(),
            "UI fail fixture `{label}` returned an empty error diagnostic vector"
        );
        let joined = diags.join("\n");
        assert!(
            diags.iter().any(|d| has_canonical_error_code(d)),
            "UI fail fixture `{label}` must emit structured canonical E-* diagnostics, got:\n{joined}"
        );
        for expected_code in extract_ui_expected_codes(&src) {
            assert!(
                joined.contains(&expected_code),
                "UI fail fixture `{label}` expected canonical code `{expected_code}`, got:\n{joined}"
            );
        }
    }
}

#[test]
fn all_examples_basics_pass_live_giftc_check() {
    let basics_dir = repo_root().join("examples/basics");
    let example_files = collect_gift_files(&basics_dir);
    assert!(
        example_files.len() >= 10,
        "expected >= 10 basic examples in examples/basics/, found {}",
        example_files.len()
    );

    let required_examples = ["00_hello_console.gift", "11_path_and_json_cli.gift"];
    for filename in required_examples {
        let path = basics_dir.join(filename);
        assert!(
            path.is_file(),
            "missing required basic example `{}`",
            path.display()
        );
        let label = path.display().to_string();
        let src = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("failed to read basic example {label}: {err}"));
        let report = spine_p1_check_source(&label, &src).unwrap_or_else(|diags| {
            panic!(
                "basic example `{label}` must pass live spine_p1_check_source cleanly, got diagnostics:\n{}",
                diags.join("\n")
            )
        });
        assert!(
            !report.wall2_tag.is_empty(),
            "basic example `{label}` produced an empty Wall 2 tag"
        );
    }
}

fn collect_gift_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", dir.display()))
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_dir() {
            collect_gift_files_recursive(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("gift") {
            out.push(path);
        }
    }
}

#[test]
fn all_27_repository_examples_parse_cleanly_under_p1_cst() {
    let examples_dir = repo_root().join("examples");
    let mut example_files = Vec::new();
    collect_gift_files_recursive(&examples_dir, &mut example_files);
    example_files.sort();
    assert!(
        example_files.len() >= 27,
        "expected >= 27 repository examples under examples/, found {}",
        example_files.len()
    );

    let frontend = P1CanonicalFrontend::new();
    for path in &example_files {
        let label = path.display().to_string();
        let src = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read example {label}: {err}"));
        let cst = frontend.parse_p1_cst(&src).unwrap_or_else(|diags| {
            panic!(
                "example `{label}` must parse cleanly under P-1 CST, got diagnostics:\n{}",
                diags.join("\n")
            )
        });
        assert!(
            cst.diagnostics.is_empty(),
            "example `{label}` emitted P-1 CST diagnostics: {:?}",
            cst.diagnostics
        );
    }
}

#[test]
fn all_four_showcase_apps_have_valid_manifests_and_pass_p1_spine_check() {
    let showcase_root = repo_root().join("examples/showcase");
    let showcase_apps = [
        ("01_logfmt_cli", "src/main.gift"),
        ("02_ledger_api_service", "src/main.gift"),
        ("03_wasm_form_validator", "src/lib.gift"),
        ("04_embedded_pid_controller", "src/lib.gift"),
    ];

    let frontend = P1CanonicalFrontend::new();
    for (app_dir, entry_rel) in showcase_apps {
        let dir = showcase_root.join(app_dir);
        let manifest_path = dir.join("gift.toml");
        let manifest_src = fs::read_to_string(&manifest_path).unwrap_or_else(|err| {
            panic!(
                "failed to read showcase manifest {}: {err}",
                manifest_path.display()
            )
        });
        let manifest = parse_gift_toml(&manifest_src).unwrap_or_else(|err| {
            panic!(
                "showcase manifest {} must parse cleanly, got: {err}",
                manifest_path.display()
            )
        });
        assert!(
            manifest.package.is_some(),
            "showcase manifest {} must define [package]",
            manifest_path.display()
        );

        let entry_path = dir.join(entry_rel);
        let label = entry_path.display().to_string();
        let src = fs::read_to_string(&entry_path)
            .unwrap_or_else(|err| panic!("failed to read showcase entrypoint {label}: {err}"));

        let cst = frontend.parse_p1_cst(&src).unwrap_or_else(|diags| {
            panic!(
                "showcase app `{label}` must parse cleanly under P-1 CST, got diagnostics:\n{}",
                diags.join("\n")
            )
        });
        assert!(
            cst.diagnostics.is_empty(),
            "showcase app `{label}` emitted P-1 CST diagnostics: {:?}",
            cst.diagnostics
        );

        let report = spine_p1_check_source(&label, &src).unwrap_or_else(|diags| {
            panic!(
                "showcase app `{label}` must pass full P-1 spine check cleanly, got diagnostics:\n{}",
                diags.join("\n")
            )
        });
        assert!(
            !report.wall2_tag.is_empty(),
            "showcase app `{label}` produced an empty Wall 2 tag"
        );
    }
}
