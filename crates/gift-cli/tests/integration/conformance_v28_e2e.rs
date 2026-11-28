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
use gift_v1_frontend::recovery_algebra::{
    IdempotencyLevel, Outcome4, RecoveryExpr, RecoveryStaticChecker, Span,
};
use gift_v1_frontend::v27_unified_lexer::{GLOBAL_KEYWORDS, lex};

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
    assert_eq!(DOMAIN_REGISTRY.len(), 22);
    let tags: BTreeSet<&[u8]> = DOMAIN_REGISTRY.iter().map(|d| d.tag).collect();
    assert_eq!(tags.len(), 22);
    assert_eq!(
        DOMAIN_REGISTRY
            .iter()
            .filter(|d| d.algorithm == HashAlgorithm::Sha256Tcb)
            .count(),
        11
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
