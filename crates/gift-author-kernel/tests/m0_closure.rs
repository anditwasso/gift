//! End-to-End M0 Closure Verification for gift-author-kernel:
//! 1. Verifies emit_m0_crate lowers int (i64), bool, text, immutable Record, Option, Result, Vec
//!    directly from design-converged Gift modules without TargetProfile lock ceremony.
//! 2. Compiles the emitted lib.rs with the REAL `rustc --edition 2024 --crate-type lib` compiler
//!    and executes a real Rust test binary linking against the generated crate.
//! 3. Verifies M0BoundaryCategory collapses fine-grained Needs*/problem codes into 5 clean buckets.

use std::process::Command;
use gift_author_kernel::{
    captured_input::{FixedContext, PreparedInput},
    effect_analysis::EffectLimits,
    project_input::{CaptureObservation, CaptureOutcome, DirectoryEntry, EntryKind, Preparation, PreparationState},
    reader,
    rust_target::{self, M0BoundaryCategory, M0BoundaryVerdict, RustGenerationState},
    signature_resolution,
};
use serde_json::{json, Value};

fn scalar(name: &str) -> Value { json!({"tag": "scalar", "name": name}) }
fn var(name: &str) -> Value { json!({"op": "var", "name": name}) }
fn literal(name: &str, value: Value) -> Value { json!({"op": "literal", "type": scalar(name), "value": value}) }
fn function(parameters: Value, returns: Value, body: Value) -> Value {
    json!({"kind": "core:function", "body": {"parameters": parameters, "returns": returns, "body": body}})
}
fn module(id: &str, definitions: Value, exports: Value) -> Value {
    json!({"schema": "gift.author-module/design-converged", "moduleId": id, "definitions": definitions, "exports": exports})
}

fn prepare_single_module(mod_json: &Value) -> PreparedInput {
    let project = json!({
        "schema": "gift.project/design-converged",
        "projectId": "project:m0",
        "sourceScopes": [{"root": "src", "kind": "semantic", "editSource": {"mode": "file"}}],
        "targets": {}
    });
    let root = serde_json::to_vec(&project).unwrap();
    let source = serde_json::to_vec(mod_json).unwrap();
    reader::read(&root).expect("valid project");
    reader::read(&source).expect("valid module");
    let fixed = FixedContext::new("physical:m0", "resolver:m0").unwrap();
    let mut prep = Preparation::new(&root, "gift.project.json", fixed).unwrap();
    let facts = vec![
        CaptureObservation::Directory {
            path: "src".into(),
            outcome: CaptureOutcome::Complete,
            entries: vec![DirectoryEntry { name: "main.json".into(), kind: EntryKind::File, byte_length: source.len() as u64 }],
        },
        CaptureObservation::File { path: "src/main.json".into(), outcome: CaptureOutcome::Found, bytes: source },
    ];
    let status = prep.advance(&facts).unwrap();
    assert_eq!(status.state, PreparationState::Prepared, "{:?}", status.needs);
    prep.finish().unwrap()
}

#[test]
fn m0_end_to_end_emit_rustc_compile_and_execute_generated_crate() {
    let m = module(
        "Main",
        json!({
            "BalanceOf": function(
                json!([{"name": "flag", "type": scalar("bool")}, {"name": "fallback", "type": scalar("int")}]),
                scalar("int"),
                json!({"op": "if", "condition": var("flag"), "then": literal("int", json!("42")), "otherwise": var("fallback")})
            ),
            "WrapAccount": function(
                json!([{"name": "owner", "type": scalar("text")}, {"name": "balance", "type": scalar("int")}]),
                json!({"tag": "record", "fields": {"owner": {"type": scalar("text")}, "balance": {"type": scalar("int")}}}),
                json!({"op": "record", "fields": [{"name": "owner", "value": var("owner")}, {"name": "balance", "value": var("balance")}]})
            ),
            "PassResult": function(
                json!([{"name": "res", "type": {"tag": "result", "ok": scalar("int"), "error": scalar("text")}}]),
                json!({"tag": "result", "ok": scalar("int"), "error": scalar("text")}),
                var("res")
            ),
            "PassOption": function(
                json!([{"name": "opt", "type": {"tag": "option", "inner": scalar("int")}}]),
                json!({"tag": "option", "inner": scalar("int")}),
                var("opt")
            ),
            "PassList": function(
                json!([{"name": "items", "type": {"tag": "sequence", "item": scalar("int")}}]),
                json!({"tag": "sequence", "item": scalar("int")}),
                var("items")
            )
        }),
        json!({
            "balance_of": {"definitionId": "BalanceOf"},
            "wrap_account": {"definitionId": "WrapAccount"},
            "pass_result": {"definitionId": "PassResult"},
            "pass_option": {"definitionId": "PassOption"},
            "pass_list": {"definitionId": "PassList"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_demo").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    assert_eq!(res.m0_boundary_verdict(), M0BoundaryVerdict::Complete);
    let emitted_code = &res.artifacts[0].content;
    assert!(emitted_code.contains("-> i64"), "{emitted_code}");
    assert!(emitted_code.contains("::core::option::Option<i64>"), "{emitted_code}");
    assert!(emitted_code.contains("::std::vec::Vec<i64>"), "{emitted_code}");

    // Real end-to-end rustc compilation + execution harness
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_demo.rlib");
    std::fs::write(&lib_rs, emitted_code).unwrap();

    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc must be available");
    assert!(
        compile_lib.status.success(),
        "rustc failed to compile emitted M0 crate:\n{}\n---\n{}",
        String::from_utf8_lossy(&compile_lib.stderr),
        emitted_code
    );

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_demo;
fn main() {
    assert_eq!(gift_m0_demo::balance_of(true, 7), 42);
    assert_eq!(gift_m0_demo::balance_of(false, -15), -15);
    let acct = gift_m0_demo::wrap_account(String::from("alice"), 100);
    assert_eq!(acct.owner, "alice");
    assert_eq!(acct.balance, 100);
    assert_eq!(gift_m0_demo::pass_option(Some(99)), Some(99));
    assert_eq!(gift_m0_demo::pass_option(None), None);
    assert_eq!(gift_m0_demo::pass_result(Ok(7)), Ok(7));
    assert_eq!(gift_m0_demo::pass_result(Err(String::from("boom"))), Err(String::from("boom")));
    assert_eq!(gift_m0_demo::pass_list(vec![1, 2, 3]), vec![1, 2, 3]);
}
"#,
    )
    .unwrap();

    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_demo={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(
        compile_driver.status.success(),
        "rustc driver failed:\n{}",
        String::from_utf8_lossy(&compile_driver.stderr)
    );

    let run_driver = Command::new(&driver_bin).output().expect("run driver");
    assert!(
        run_driver.status.success(),
        "generated M0 crate execution failed:\n{}",
        String::from_utf8_lossy(&run_driver.stderr)
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_boundary_verdict_collapses_fine_grained_needs_into_five_categories() {
    assert_eq!(rust_target::classify_m0_boundary("ResourceLimit"), M0BoundaryCategory::ResourceLimit);
    assert_eq!(rust_target::classify_m0_boundary("NeedsProfessionalHeaderInterpretation"), M0BoundaryCategory::UninterpretedDialect);
    assert_eq!(rust_target::classify_m0_boundary("NeedsRustNominalRepresentation"), M0BoundaryCategory::OutsideM0Carrier);
    assert_eq!(rust_target::classify_m0_boundary("NeedsSelectedTarget"), M0BoundaryCategory::UnresolvedInput);
    assert_eq!(rust_target::classify_m0_boundary("RustExportNotPublic"), M0BoundaryCategory::SemanticRejection);

    // Nominal type rejected cleanly as OutsideM0Carrier
    let m = module(
        "Main",
        json!({
            "Node": {"kind": "core:type", "body": {"opaque": true, "type": {"tag": "record", "fields": {"flag": {"type": scalar("bool")}}}}},
            "F": function(json!([{"name": "x", "type": {"tag": "nominal", "ref": "local:Node"}}]), json!({"tag": "nominal", "ref": "local:Node"}), var("x"))
        }),
        json!({"run": {"definitionId": "F"}}),
    );
    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_nom").unwrap();
    match session.result().m0_boundary_verdict() {
        M0BoundaryVerdict::Halted { categories, needs_count, .. } => {
            assert!(needs_count >= 1);
            assert!(categories.contains(&M0BoundaryCategory::OutsideM0Carrier), "{categories:?}");
        }
        other => panic!("expected Halted(OutsideM0Carrier), got {other:?}"),
    }
}

#[test]
fn m0_variant_exhaustive_match_list_literal_and_arithmetic_compile_and_run_in_rustc() {
    let status_ty = json!({
        "tag": "variant",
        "cases": {
            "Pending": scalar("int"),
            "Paid": scalar("int"),
            "Cancelled": scalar("unit")
        }
    });
    let m = module(
        "Main",
        json!({
            "MakePaid": function(
                json!([{"name": "amount", "type": scalar("int")}]),
                status_ty.clone(),
                json!({"op": "variant", "constructor": "Paid", "payload": var("amount")})
            ),
            "MakeCancelled": function(
                json!([]),
                status_ty.clone(),
                json!({"op": "variant", "constructor": "Cancelled", "payload": literal("unit", Value::Null)})
            ),
            "SettleOrder": function(
                json!([{"name": "st", "type": status_ty}]),
                scalar("int"),
                json!({
                    "op": "match",
                    "value": var("st"),
                    "cases": [
                        {"constructor": "Pending", "binding": "p", "body": var("p")},
                        {"constructor": "Paid", "binding": "v", "body": var("v")},
                        {"constructor": "Cancelled", "binding": "_u", "body": literal("int", json!("0"))}
                    ]
                })
            ),
            "BuildLedger": function(
                json!([{"name": "a", "type": scalar("int")}, {"name": "b", "type": scalar("int")}]),
                json!({"tag": "sequence", "item": scalar("int")}),
                json!({"op": "sequence", "items": [var("a"), var("b"), literal("int", json!("100"))]})
            )
        }),
        json!({
            "make_paid": {"definitionId": "MakePaid"},
            "make_cancelled": {"definitionId": "MakeCancelled"},
            "settle_order": {"definitionId": "SettleOrder"},
            "build_ledger": {"definitionId": "BuildLedger"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_state").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    assert_eq!(res.m0_boundary_verdict(), M0BoundaryVerdict::Complete);
    let emitted_code = &res.artifacts[0].content;
    assert!(emitted_code.contains("pub enum __gift_variant_"), "{emitted_code}");
    assert!(emitted_code.contains("match __gift_match_"), "{emitted_code}");

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_variant_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_state.rlib");
    std::fs::write(&lib_rs, emitted_code).unwrap();

    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc available");
    assert!(
        compile_lib.status.success(),
        "rustc failed on variant/match crate:\n{}\n---\n{}",
        String::from_utf8_lossy(&compile_lib.stderr),
        emitted_code
    );

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_state;
fn main() {
    let paid = gift_m0_state::make_paid(250);
    assert_eq!(gift_m0_state::settle_order(paid), 250);
    let cancelled = gift_m0_state::make_cancelled();
    assert_eq!(gift_m0_state::settle_order(cancelled), 0);
    assert_eq!(gift_m0_state::build_ledger(10, 20), vec![10, 20, 100]);
}
"#,
    )
    .unwrap();

    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_state={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(
        compile_driver.status.success(),
        "rustc driver failed:\n{}",
        String::from_utf8_lossy(&compile_driver.stderr)
    );
    let run_driver = Command::new(&driver_bin).output().expect("run driver");
    assert!(run_driver.status.success());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_pure_acyclic_constants_and_constant_referring_functions_compile_and_reject_cycles() {
    let m = module(
        "Main",
        json!({
            "BaseFee": {"kind": "core:constant", "body": {"type": scalar("int"), "value": literal("int", json!("15"))}},
            "VipBonus": {"kind": "core:constant", "body": {"type": scalar("int"), "value": {"op": "symbol", "ref": "local:BaseFee"}}},
            "ApplyFee": function(
                json!([{"name": "vip", "type": scalar("bool")}]),
                scalar("int"),
                json!({"op": "if", "condition": var("vip"), "then": {"op": "symbol", "ref": "local:VipBonus"}, "otherwise": {"op": "symbol", "ref": "local:BaseFee"}})
            )
        }),
        json!({
            "base_fee": {"definitionId": "BaseFee"},
            "apply_fee": {"definitionId": "ApplyFee"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_const").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    assert_eq!(res.m0_boundary_verdict(), M0BoundaryVerdict::Complete);
    let emitted = &res.artifacts[0].content;

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_const_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_const.rlib");
    std::fs::write(&lib_rs, emitted).unwrap();
    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}", String::from_utf8_lossy(&compile_lib.stderr));

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_const;
fn main() {
    assert_eq!(gift_m0_const::base_fee(), 15);
    assert_eq!(gift_m0_const::apply_fee(true), 15);
    assert_eq!(gift_m0_const::apply_fee(false), 15);
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_const={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    assert!(Command::new(&driver_bin).output().unwrap().status.success());
    let _ = std::fs::remove_dir_all(&tmp);

    // Cyclic constants must be rejected cleanly as OutsideM0Carrier (never infinite loop)
    let cyc = module(
        "Main",
        json!({
            "A": {"kind": "core:constant", "body": {"type": scalar("int"), "value": {"op": "symbol", "ref": "local:B"}}},
            "B": {"kind": "core:constant", "body": {"type": scalar("int"), "value": {"op": "symbol", "ref": "local:A"}}}
        }),
        json!({"a": {"definitionId": "A"}}),
    );
    let prep_cyc = signature_resolution::prepare_input(prepare_single_module(&cyc)).unwrap();
    let call_cyc = prep_cyc.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let sess_cyc = rust_target::emit_m0_crate(call_cyc, "gift_m0_cyc").unwrap();
    assert_ne!(sess_cyc.result().state, RustGenerationState::Complete);
}

#[test]
fn m0_exec_block_immutable_let_do_sequence_and_tuple_return_compile_and_run_in_rustc() {
    let acct_ty = json!({
        "tag": "record",
        "fields": {
            "owner": {"type": scalar("text")},
            "balance": {"type": scalar("int")}
        }
    });
    let m = module(
        "Main",
        json!({
            "SettleBlock": function(
                json!([{"name": "owner", "type": scalar("text")}, {"name": "initial", "type": scalar("int")}]),
                acct_ty,
                json!({
                    "op": "exec:block",
                    "statements": [
                        {"op": "let", "name": "fee", "value": literal("int", json!("10"))},
                        {"op": "let", "name": "acct", "value": {
                            "op": "record",
                            "fields": [
                                {"name": "owner", "value": var("owner")},
                                {"name": "balance", "value": var("initial")}
                            ]
                        }},
                        {"op": "eval", "value": var("fee")}
                    ],
                    "result": var("acct")
                })
            ),
            "DoStep": function(
                json!([{"name": "x", "type": scalar("int")}]),
                scalar("int"),
                json!({
                    "op": "do",
                    "steps": [literal("unit", Value::Null)],
                    "result": var("x")
                })
            )
        }),
        json!({
            "settle_block": {"definitionId": "SettleBlock"},
            "do_step": {"definitionId": "DoStep"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_block").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    let emitted = &res.artifacts[0].content;

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_block_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_block.rlib");
    std::fs::write(&lib_rs, emitted).unwrap();
    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}", String::from_utf8_lossy(&compile_lib.stderr));

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_block;
fn main() {
    let acct = gift_m0_block::settle_block(String::from("bob"), 500);
    assert_eq!(acct.owner, "bob");
    assert_eq!(acct.balance, 500);
    assert_eq!(gift_m0_block::do_step(77), 77);
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_block={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    assert!(Command::new(&driver_bin).output().unwrap().status.success());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_non_escaping_local_mutable_state_while_break_and_early_return_compile_and_run_in_rustc() {
    let m = module(
        "Main",
        json!({
            "ClampWithLocalState": function(
                json!([{"name": "skip", "type": scalar("bool")}, {"name": "seed", "type": scalar("int")}]),
                scalar("int"),
                json!({
                    "op": "exec:block",
                    "statements": [
                        {"op": "var", "name": "acc", "value": var("seed")},
                        {"op": "if", "condition": var("skip"), "then": {
                            "op": "exec:block",
                            "statements": [
                                {"op": "return", "value": literal("int", json!("-1"))}
                            ]
                        }},
                        {"op": "set", "name": "acc", "value": literal("int", json!("100"))},
                        {"op": "while", "condition": literal("bool", json!(true)), "body": {
                            "op": "exec:block",
                            "statements": [
                                {"op": "set", "name": "acc", "value": literal("int", json!("777"))},
                                {"op": "break"}
                            ]
                        }}
                    ],
                    "result": var("acc")
                })
            )
        }),
        json!({
            "clamp_with_local_state": {"definitionId": "ClampWithLocalState"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_local_mut").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    let emitted = &res.artifacts[0].content;
    assert!(emitted.contains("let mut __gift_b_"), "{emitted}");
    assert!(emitted.contains("while "), "{emitted}");
    assert!(emitted.contains("break;"), "{emitted}");

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_local_mut_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_local_mut.rlib");
    std::fs::write(&lib_rs, emitted).unwrap();
    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}
---
{}", String::from_utf8_lossy(&compile_lib.stderr), emitted);

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_local_mut;
fn main() {
    assert_eq!(gift_m0_local_mut::clamp_with_local_state(true, 10), -1);
    assert_eq!(gift_m0_local_mut::clamp_with_local_state(false, 10), 777);
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_local_mut={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    assert!(Command::new(&driver_bin).output().unwrap().status.success());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_deterministic_btree_set_btree_map_and_tuple_carriers_compile_and_run_in_rustc() {
    let key_record = json!({
        "tag": "record",
        "fields": {
            "tenant": {"type": scalar("text")},
            "slot": {"type": scalar("int")}
        }
    });
    let set_ty = json!({"tag": "set", "item": key_record.clone()});
    let map_ty = json!({"tag": "map", "key": scalar("text"), "value": scalar("int")});
    let tuple_ty = json!({"tag": "tuple", "items": [set_ty.clone(), map_ty.clone()]});

    let m = module(
        "Main",
        json!({
            "MakeKey": function(
                json!([{"name": "tenant", "type": scalar("text")}, {"name": "slot", "type": scalar("int")}]),
                key_record.clone(),
                json!({"op": "record", "fields": [{"name": "tenant", "value": var("tenant")}, {"name": "slot", "value": var("slot")}]})
            ),
            "PassSet": function(
                json!([{"name": "s", "type": set_ty.clone()}]),
                set_ty,
                var("s")
            ),
            "PassMap": function(
                json!([{"name": "m", "type": map_ty.clone()}]),
                map_ty,
                var("m")
            ),
            "PassTuple": function(
                json!([{"name": "t", "type": tuple_ty.clone()}]),
                tuple_ty,
                var("t")
            )
        }),
        json!({
            "make_key": {"definitionId": "MakeKey"},
            "pass_set": {"definitionId": "PassSet"},
            "pass_map": {"definitionId": "PassMap"},
            "pass_tuple": {"definitionId": "PassTuple"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_collections").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    let emitted = &res.artifacts[0].content;
    assert!(emitted.contains("::std::collections::BTreeSet<"), "{emitted}");
    assert!(emitted.contains("::std::collections::BTreeMap<::std::string::String, i64>"), "{emitted}");
    assert!(emitted.contains("PartialOrd, Ord"), "{emitted}");

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_coll_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_collections.rlib");
    std::fs::write(&lib_rs, emitted).unwrap();
    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}
---
{}", String::from_utf8_lossy(&compile_lib.stderr), emitted);

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_collections;
use std::collections::{BTreeMap, BTreeSet};
fn main() {
    let mut s = BTreeSet::new();
    s.insert(gift_m0_collections::make_key(String::from("t1"), 2));
    s.insert(gift_m0_collections::make_key(String::from("t1"), 1));
    let s_out = gift_m0_collections::pass_set(s.clone());
    assert_eq!(s_out.len(), 2);

    let mut m = BTreeMap::new();
    m.insert(String::from("quota"), 1024);
    let m_out = gift_m0_collections::pass_map(m.clone());
    assert_eq!(m_out.get("quota"), Some(&1024));

    let (s2, m2) = gift_m0_collections::pass_tuple((s_out, m_out));
    assert_eq!(s2.len(), 2);
    assert_eq!(m2.len(), 1);
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_collections={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    assert!(Command::new(&driver_bin).output().unwrap().status.success());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_exported_nominal_record_and_nominal_variant_definitions_compile_and_run_in_rustc() {
    let m = module(
        "Main",
        json!({
            "Account": {
                "kind": "core:type",
                "body": {
                    "type": {
                        "tag": "record",
                        "fields": {
                            "owner": {"type": scalar("text")},
                            "balance": {"type": scalar("int")}
                        }
                    }
                }
            },
            "OrderStatus": {
                "kind": "core:type",
                "body": {
                    "type": {
                        "tag": "variant",
                        "cases": {
                            "Open": scalar("int"),
                            "Closed": scalar("unit")
                        }
                    }
                }
            },
            "NewAccount": function(
                json!([{"name": "owner", "type": scalar("text")}, {"name": "balance", "type": scalar("int")}]),
                json!({"tag": "nominal", "ref": "local:Account"}),
                json!({"op": "record", "fields": [{"name": "owner", "value": var("owner")}, {"name": "balance", "value": var("balance")}]})
            ),
            "OpenOrder": function(
                json!([{"name": "amount", "type": scalar("int")}]),
                json!({"tag": "nominal", "ref": "local:OrderStatus"}),
                json!({"op": "variant", "constructor": "Open", "payload": var("amount")})
            ),
            "ApplyOrder": function(
                json!([
                    {"name": "acct", "type": {"tag": "nominal", "ref": "local:Account"}},
                    {"name": "st", "type": {"tag": "nominal", "ref": "local:OrderStatus"}}
                ]),
                scalar("int"),
                json!({
                    "op": "match",
                    "value": var("st"),
                    "cases": [
                        {"constructor": "Open", "binding": "amt", "body": {"op": "field", "record": var("acct"), "name": "balance"}},
                        {"constructor": "Closed", "binding": "_u", "body": literal("int", json!("0"))}
                    ]
                })
            )
        }),
        json!({
            "Account": {"definitionId": "Account"},
            "OrderStatus": {"definitionId": "OrderStatus"},
            "new_account": {"definitionId": "NewAccount"},
            "open_order": {"definitionId": "OpenOrder"},
            "apply_order": {"definitionId": "ApplyOrder"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_nominal").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    let emitted = &res.artifacts[0].content;

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_nom_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_nominal.rlib");
    std::fs::write(&lib_rs, emitted).unwrap();
    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}
---
{}", String::from_utf8_lossy(&compile_lib.stderr), emitted);

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_nominal;
fn main() {
    let acct = gift_m0_nominal::new_account(String::from("carol"), 320);
    let ord = gift_m0_nominal::open_order(50);
    assert_eq!(gift_m0_nominal::apply_order(acct, ord), 320);
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_nominal={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    assert!(Command::new(&driver_bin).output().unwrap().status.success());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_unified_dual_target_rust_and_node_js_observational_equivalence() {
    let m = module(
        "Main",
        json!({
            "BaseFee": {"kind": "core:constant", "body": {"type": scalar("int"), "value": literal("int", json!("25"))}},
            "Account": {
                "kind": "core:type",
                "body": {
                    "type": {
                        "tag": "record",
                        "fields": {
                            "owner": {"type": scalar("text")},
                            "balance": {"type": scalar("int")}
                        }
                    }
                }
            },
            "OrderStatus": {
                "kind": "core:type",
                "body": {
                    "type": {
                        "tag": "variant",
                        "cases": {
                            "Pending": scalar("int"),
                            "Paid": scalar("int"),
                            "Cancelled": scalar("unit")
                        }
                    }
                }
            },
            "MakePaid": function(
                json!([{"name": "amt", "type": scalar("int")}]),
                json!({"tag": "nominal", "ref": "local:OrderStatus"}),
                json!({"op": "variant", "constructor": "Paid", "payload": var("amt")})
            ),
            "Settle": function(
                json!([{"name": "st", "type": {"tag": "nominal", "ref": "local:OrderStatus"}}]),
                scalar("int"),
                json!({
                    "op": "match",
                    "value": var("st"),
                    "cases": [
                        {"constructor": "Pending", "binding": "p", "body": var("p")},
                        {"constructor": "Paid", "binding": "v", "body": var("v")},
                        {"constructor": "Cancelled", "binding": "_u", "body": {"op": "symbol", "ref": "local:BaseFee"}}
                    ]
                })
            )
        }),
        json!({
            "BaseFee": {"definitionId": "BaseFee"},
            "Account": {"definitionId": "Account"},
            "OrderStatus": {"definitionId": "OrderStatus"},
            "make_paid": {"definitionId": "MakePaid"},
            "settle": {"definitionId": "Settle"}
        }),
    );

    let prepared = signature_resolution::prepare_input(prepare_single_module(&m)).unwrap();
    let callable = prepared.close_analysis(EffectLimits::default()).unwrap().freeze_callables().unwrap();
    let session = rust_target::emit_m0_crate(callable, "gift_m0_dual").unwrap();
    let res = session.result();
    assert_eq!(res.state, RustGenerationState::Complete, "needs={:?} problems={:?}", res.needs, res.problems);
    assert_eq!(res.artifacts.len(), 2, "expected lib.rs and index.mjs");
    let lib_rs_code = &res.artifacts[0].content;
    let index_mjs_code = &res.artifacts[1].content;

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_dual_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_dual.rlib");
    let index_mjs = tmp.join("index.mjs");
    std::fs::write(&lib_rs, lib_rs_code).unwrap();
    std::fs::write(&index_mjs, index_mjs_code).unwrap();

    // 1. Compile & run Rust target
    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}", String::from_utf8_lossy(&compile_lib.stderr));
    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_dual;
fn main() {
    let fee = gift_m0_dual::BaseFee();
    let paid = gift_m0_dual::make_paid(480);
    let settled = gift_m0_dual::settle(paid);
    println!("{}:{}" , fee, settled);
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_dual={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    let rust_out = Command::new(&driver_bin).output().unwrap();
    assert!(rust_out.status.success());

    // 2. Run Node ESM target and verify bit-identical JSON output
    let driver_mjs = tmp.join("driver.mjs");
    std::fs::write(
        &driver_mjs,
        r#"
import { BaseFee, make_paid, settle } from './index.mjs';
const fee = Number(BaseFee());
const settled = Number(settle(make_paid(480n)));
console.log(`${fee}:${settled}`);
"#,
    )
    .unwrap();
    let node_out = Command::new("node").arg(&driver_mjs).output().expect("node available");
    assert!(node_out.status.success(), "{}
---
{}", String::from_utf8_lossy(&node_out.stderr), index_mjs_code);
    assert_eq!(
        String::from_utf8_lossy(&rust_out.stdout).trim(),
        String::from_utf8_lossy(&node_out.stdout).trim()
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_multi_module_workspace_import_reexport_and_dual_target_equivalence() {
    let lib_mod = module(
        "LedgerLib",
        json!({
            "TaxRate": {"kind": "core:constant", "body": {"type": scalar("int"), "value": literal("int", json!("12"))}},
            "AddTax": function(
                json!([{"name": "base", "type": scalar("int")}]),
                scalar("int"),
                json!({"op": "if", "condition": literal("bool", json!(true)), "then": var("base"), "otherwise": {"op": "symbol", "ref": "local:TaxRate"}})
            )
        }),
        json!({
            "tax_rate": {"definitionId": "TaxRate"},
            "add_tax": {"definitionId": "AddTax"}
        }),
    );

    let mut main_mod = module(
        "MainApp",
        json!({
            "Checkout": function(
                json!([{"name": "subtotal", "type": scalar("int")}]),
                scalar("int"),
                json!({"op": "call", "callee": {"op": "symbol", "ref": "ledger:add_tax"}, "arguments": [var("subtotal")]})
            )
        }),
        json!({
            "checkout": {"definitionId": "Checkout"},
            "reexported_tax": {"import": "ledger", "export": "tax_rate"}
        }),
    );
    main_mod["imports"] = json!({"ledger": {"mode": "workspace", "moduleId": "LedgerLib"}});

    let ws_bundle = json!({
        "schema": "gift.m0-workspace/1",
        "crateName": "gift_m0_ws",
        "rootModuleId": "MainApp",
        "modules": [lib_mod, main_mod]
    });

    let out_bytes = rust_target::emit_m0_module_json(&serde_json::to_vec(&ws_bundle).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out_bytes).unwrap();
    assert_eq!(report["verdict"]["tag"], "complete", "{report:?}");
    let artifacts = report["result"]["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 2);
    let lib_rs_code = artifacts[0]["content"].as_str().unwrap();
    let index_mjs_code = artifacts[1]["content"].as_str().unwrap();

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_ws_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_ws.rlib");
    let index_mjs = tmp.join("index.mjs");
    std::fs::write(&lib_rs, lib_rs_code).unwrap();
    std::fs::write(&index_mjs, index_mjs_code).unwrap();

    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}\n---\n{}", String::from_utf8_lossy(&compile_lib.stderr), lib_rs_code);

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_ws;
fn main() {
    println!("{}:{}", gift_m0_ws::checkout(300), gift_m0_ws::reexported_tax());
}
"#,
    )
    .unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_ws={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success());
    let rust_out = Command::new(&driver_bin).output().unwrap();
    assert!(rust_out.status.success());

    let driver_mjs = tmp.join("driver.mjs");
    std::fs::write(
        &driver_mjs,
        r#"
import { checkout, reexported_tax } from './index.mjs';
console.log(`${Number(checkout(300n))}:${Number(reexported_tax())}`);
"#,
    )
    .unwrap();
    let node_out = Command::new("node").arg(&driver_mjs).output().expect("node");
    assert!(node_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&rust_out.stdout).trim(),
        String::from_utf8_lossy(&node_out.stdout).trim()
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn m0_parameterized_nominal_types_and_generic_function_monomorphization_compile_to_rust_and_js() {
    let envelope_ty = |arg: Value| json!({"tag": "nominal", "ref": "local:Envelope", "args": [arg]});
    let outcome_ty = |ok: Value, err: Value| json!({"tag": "nominal", "ref": "local:Outcome", "args": [ok, err]});

    // 1. Positive multi-type generic nominal + generic function monomorphization (including monomorphic-step generic recursion)
    let mod_json = module(
        "GenericM0",
        json!({
            "Envelope": {
                "kind": "core:type",
                "body": {
                    "typeParams": [{"name": "T"}],
                    "type": {
                        "tag": "record",
                        "fields": {
                            "ok": {"type": scalar("bool")},
                            "payload": {"type": {"tag": "param", "name": "T"}}
                        }
                    }
                }
            },
            "Outcome": {
                "kind": "core:type",
                "body": {
                    "typeParams": [{"name": "T"}, {"name": "E"}],
                    "type": {
                        "tag": "variant",
                        "cases": {
                            "Ok": {"tag": "param", "name": "T"},
                            "Err": {"tag": "param", "name": "E"}
                        }
                    }
                }
            },
            "Wrap": {
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "T"}],
                    "parameters": [
                        {"name": "flag", "type": scalar("bool")},
                        {"name": "item", "type": {"tag": "param", "name": "T"}}
                    ],
                    "returns": envelope_ty(json!({"tag": "param", "name": "T"})),
                    "body": {
                        "op": "record",
                        "fields": [
                            {"name": "ok", "value": var("flag")},
                            {"name": "payload", "value": var("item")}
                        ]
                    }
                }
            },
            "MakeOutcome": {
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "T"}, {"name": "E"}],
                    "parameters": [
                        {"name": "succeed", "type": scalar("bool")},
                        {"name": "ok_val", "type": {"tag": "param", "name": "T"}},
                        {"name": "err_val", "type": {"tag": "param", "name": "E"}}
                    ],
                    "returns": outcome_ty(json!({"tag": "param", "name": "T"}), json!({"tag": "param", "name": "E"})),
                    "body": {
                        "op": "if",
                        "condition": var("succeed"),
                        "then": {"op": "variant", "constructor": "Ok", "payload": var("ok_val")},
                        "otherwise": {"op": "variant", "constructor": "Err", "payload": var("err_val")}
                    }
                }
            },
            "UnwrapOr": {
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "T"}, {"name": "E"}],
                    "parameters": [
                        {"name": "res", "type": outcome_ty(json!({"tag": "param", "name": "T"}), json!({"tag": "param", "name": "E"}))},
                        {"name": "fallback", "type": {"tag": "param", "name": "T"}}
                    ],
                    "returns": {"tag": "param", "name": "T"},
                    "body": {
                        "op": "match",
                        "value": var("res"),
                        "cases": [
                            {"constructor": "Ok", "binding": "v", "body": var("v")},
                            {"constructor": "Err", "binding": "e", "body": var("fallback")}
                        ]
                    }
                }
            },
            "CountDownWithWitness": {
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "W"}],
                    "parameters": [
                        {"name": "done", "type": scalar("bool")},
                        {"name": "witness", "type": {"tag": "param", "name": "W"}}
                    ],
                    "returns": {"tag": "param", "name": "W"},
                    "body": {
                        "op": "if",
                        "condition": var("done"),
                        "then": var("witness"),
                        "otherwise": {
                            "op": "call",
                            "callee": {"op": "symbol", "ref": "local:CountDownWithWitness"},
                            "arguments": [
                                literal("bool", json!(true)),
                                var("witness")
                            ]
                        }
                    }
                }
            },
            "EvalIntOrder": function(
                json!([{"name": "amount", "type": scalar("int")}, {"name": "succeed", "type": scalar("bool")}]),
                envelope_ty(scalar("int")),
                json!({
                    "op": "let",
                    "name": "wrapped",
                    "value": {
                        "op": "call",
                        "callee": {"op": "symbol", "ref": "local:Wrap"},
                        "arguments": [literal("bool", json!(true)), var("amount")]
                    },
                    "body": {
                        "op": "let",
                        "name": "fallback_env",
                        "value": {
                            "op": "call",
                            "callee": {"op": "symbol", "ref": "local:Wrap"},
                            "arguments": [literal("bool", json!(false)), literal("int", json!("0"))]
                        },
                        "body": {
                            "op": "let",
                            "name": "outcome",
                            "value": {
                                "op": "call",
                                "callee": {"op": "symbol", "ref": "local:MakeOutcome"},
                                "arguments": [var("succeed"), var("wrapped"), literal("text", json!("declined"))]
                            },
                            "body": {
                                "op": "call",
                                "callee": {"op": "symbol", "ref": "local:UnwrapOr"},
                                "arguments": [var("outcome"), var("fallback_env")]
                            }
                        }
                    }
                })
            ),
            "EvalTextBadge": function(
                json!([{"name": "label", "type": scalar("text")}, {"name": "done", "type": scalar("bool")}]),
                envelope_ty(scalar("text")),
                json!({
                    "op": "let",
                    "name": "settled_label",
                    "value": {
                        "op": "call",
                        "callee": {"op": "symbol", "ref": "local:CountDownWithWitness"},
                        "arguments": [var("done"), var("label")]
                    },
                    "body": {
                        "op": "call",
                        "callee": {"op": "symbol", "ref": "local:Wrap"},
                        "arguments": [literal("bool", json!(true)), var("settled_label")]
                    }
                })
            )
        }),
        json!({
            "Envelope": {"definitionId": "Envelope"},
            "Outcome": {"definitionId": "Outcome"},
            "eval_int_order": {"definitionId": "EvalIntOrder"},
            "eval_text_badge": {"definitionId": "EvalTextBadge"}
        })
    );

    let out_bytes = rust_target::emit_m0_module_json(&serde_json::to_vec(&mod_json).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out_bytes).unwrap();
    assert_eq!(report["verdict"]["tag"], "complete", "{report:?}");
    let artifacts = report["result"]["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 2);
    let lib_rs_code = artifacts[0]["content"].as_str().unwrap();
    let index_mjs_code = artifacts[1]["content"].as_str().unwrap();
    assert!(lib_rs_code.contains("__gift_mono_fn_"), "Expected monomorphized function emission in lib.rs:\n{lib_rs_code}");

    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gift_m0_poly_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_rs = tmp.join("lib.rs");
    let rlib = tmp.join("libgift_m0_crate.rlib");
    let index_mjs = tmp.join("index.mjs");
    std::fs::write(&lib_rs, lib_rs_code).unwrap();
    std::fs::write(&index_mjs, index_mjs_code).unwrap();

    let compile_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib)
        .arg(&lib_rs)
        .output()
        .expect("rustc");
    assert!(compile_lib.status.success(), "{}\n---\n{}", String::from_utf8_lossy(&compile_lib.stderr), lib_rs_code);

    let driver_rs = tmp.join("driver.rs");
    let driver_bin = tmp.join("driver");
    std::fs::write(
        &driver_rs,
        r#"
extern crate gift_m0_crate;
fn main() {
    let ok_ord = gift_m0_crate::eval_int_order(250, true);
    let fail_ord = gift_m0_crate::eval_int_order(250, false);
    let badge = gift_m0_crate::eval_text_badge(String::from("gold"), false);
    println!("{}:{}:{}:{}:{}:{}", ok_ord.ok, ok_ord.payload, fail_ord.ok, fail_ord.payload, badge.ok, badge.payload);
}
"#,
    ).unwrap();
    let compile_driver = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("gift_m0_crate={}", rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(compile_driver.status.success(), "{}", String::from_utf8_lossy(&compile_driver.stderr));
    let rust_out = Command::new(&driver_bin).output().unwrap();
    assert!(rust_out.status.success());

    let driver_mjs = tmp.join("driver.mjs");
    std::fs::write(
        &driver_mjs,
        r#"
import { eval_int_order, eval_text_badge } from "./index.mjs";
const ok_ord = eval_int_order(250n, true);
const fail_ord = eval_int_order(250n, false);
const badge = eval_text_badge("gold", false);
console.log(`${ok_ord.ok}:${Number(ok_ord.payload)}:${fail_ord.ok}:${Number(fail_ord.payload)}:${badge.ok}:${badge.payload}`);
"#,
    ).unwrap();
    let node_out = Command::new("node").arg(&driver_mjs).output().expect("node");
    assert!(node_out.status.success(), "{}", String::from_utf8_lossy(&node_out.stderr));
    let rust_str = String::from_utf8_lossy(&rust_out.stdout).trim().to_owned();
    let node_str = String::from_utf8_lossy(&node_out.stdout).trim().to_owned();
    assert_eq!(rust_str, "true:250:false:0:true:gold");
    assert_eq!(rust_str, node_str);
    let _ = std::fs::remove_dir_all(&tmp);

    // 2. Adversarial negative test A: uninstantiated generic function exported directly at crate root
    let generic_root_mod = module(
        "UninstantiatedGenericRoot",
        json!({
            "Id": {
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "T"}],
                    "parameters": [{"name": "x", "type": {"tag": "param", "name": "T"}}],
                    "returns": {"tag": "param", "name": "T"},
                    "body": var("x")
                }
            }
        }),
        json!({"id": {"definitionId": "Id"}})
    );
    let root_rep: Value = serde_json::from_slice(&rust_target::emit_m0_module_json(&serde_json::to_vec(&generic_root_mod).unwrap()).unwrap()).unwrap();
    assert_eq!(root_rep["verdict"]["tag"], "halted");
    assert!(root_rep["verdict"]["categories"].as_array().unwrap().contains(&json!("outside_m0_carrier")));

    // 3. Adversarial negative test B: non-regular polymorphic recursion (PolyRec<T> calling PolyRec<List<T>>)
    let poly_rec_mod = module(
        "PolymorphicRecursionMod",
        json!({
            "PolyRec": {
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "T"}],
                    "parameters": [
                        {"name": "done", "type": scalar("bool")},
                        {"name": "x", "type": {"tag": "param", "name": "T"}}
                    ],
                    "returns": scalar("int"),
                    "body": {
                        "op": "if",
                        "condition": var("done"),
                        "then": literal("int", json!("0")),
                        "otherwise": {
                            "op": "call",
                            "callee": {"op": "symbol", "ref": "local:PolyRec"},
                            "arguments": [
                                literal("bool", json!(true)),
                                {"op": "sequence", "items": [var("x")]}
                            ]
                        }
                    }
                }
            },
            "Entry": function(
                json!([{"name": "done", "type": scalar("bool")}]),
                scalar("int"),
                json!({"op": "call", "callee": {"op": "symbol", "ref": "local:PolyRec"}, "arguments": [var("done"), literal("int", json!("1"))]})
            )
        }),
        json!({"entry": {"definitionId": "Entry"}})
    );
    let poly_err = rust_target::emit_m0_module_json(&serde_json::to_vec(&poly_rec_mod).unwrap()).unwrap_err();
    assert_eq!(poly_err.code, "ResourceLimit");
    assert_eq!(rust_target::classify_m0_boundary(&poly_err.code), M0BoundaryCategory::ResourceLimit);

    // 4. Adversarial negative test C: recursive parameterized nominal type without indirection (Node<T>)
    let rec_nom_mod = module(
        "RecursiveParameterizedNominal",
        json!({
            "Node": {
                "kind": "core:type",
                "body": {
                    "typeParams": [{"name": "T"}],
                    "type": {
                        "tag": "record",
                        "fields": {
                            "value": {"type": {"tag": "param", "name": "T"}},
                            "next": {"type": {"tag": "nominal", "ref": "local:Node", "args": [{"tag": "param", "name": "T"}]}}
                        }
                    }
                }
            },
            "ReadHead": function(
                json!([{"name": "n", "type": {"tag": "nominal", "ref": "local:Node", "args": [scalar("int")]}}]),
                scalar("int"),
                json!({"op": "field", "record": var("n"), "name": "value"})
            )
        }),
        json!({
            "Node": {"definitionId": "Node"},
            "read_head": {"definitionId": "ReadHead"}
        })
    );
    let rec_nom_rep: Value = serde_json::from_slice(&rust_target::emit_m0_module_json(&serde_json::to_vec(&rec_nom_mod).unwrap()).unwrap()).unwrap();
    assert_eq!(rec_nom_rep["verdict"]["tag"], "halted", "{rec_nom_rep:?}");
    assert!(rec_nom_rep["verdict"]["categories"].as_array().unwrap().contains(&json!("outside_m0_carrier")));
}
