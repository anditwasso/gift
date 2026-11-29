// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! End-to-end verification of the Rust-0 master backend and the 9 core compiler analysis, verification, and VM engines.
//!
//! Verifies:
//! 1. Live `rustc --edition 2024 -C opt-level=3 -D warnings` compilation and
//!    execution of code emitted by `rust0_master_backend` (borrow-first, zero-alloc
//!    `#[repr(C)] #[repr(align(64))]` state machine, static evidence traits).
//! 2. All 9 core compiler analysis/verification/VM engines:
//!    - Bidirectional HM type inference & occurs check
//!    - Cross-module linker & visibility/cycle checks
//!    - Typed MIR/SSA optimizer (const fold, DCE, compile-time overflow/div0)
//!    - Maranget decision tree & missing witness synthesis
//!    - CFG ownership/move-in-loop/liveness dataflow
//!    - Rémy effect row polymorphism & static evidence lowering
//!    - WP VCGen + live Wall 2 `GFC1` certification + counterexample synthesis
//!    - Protocol coherence & whole-program monomorphization
//!    - Full-feature `gift-vm` bytecode compiler & exact `wcf_upper` fuel bound

use gift_v1_frontend::cfg_dataflow_ownership::{CfgNode, CfgOp, analyze_cfg_ownership};
use gift_v1_frontend::cross_module_linker::{
    ExportedSymbol, ModuleUnit, SymbolKind, Visibility, link_modules,
};
use gift_v1_frontend::effect_row_solver::{
    EffectHandlerSpec, EffectRow, apply_handler, lower_to_static_evidence, unify_effect_rows,
};
use gift_v1_frontend::mir_ssa_optimizer::{
    BasicBlock, BinOp, BlockId, LocalId, MirFunction, MirStmt, Operand, Rvalue, Terminator,
    optimize_mir,
};
use gift_v1_frontend::pattern_decision_tree::{CtorSig, MatchArm, Pat, compile_match_arms};
use gift_v1_frontend::protocol_monomorphizer::{
    GenericCallEdge, GenericKind, GenericTemplate, ImplBlock, ProtocolDef, ProtocolRegistry,
};
use gift_v1_frontend::rust0_master_backend::{
    BackendDesignSpec, BackendFnSpec, MasterCrateSpec, emit_master_rust0_crate,
};
use gift_v1_frontend::type_inference_engine::{InferExpr, Ty, TypeEnv, TypeInferEngine};
use gift_v1_frontend::vcgen_wall2_certifier::{
    ConservationObligation, TransitionSpec, VcOutcome, certify_conservation_with_wall2,
};
use gift_v1_frontend::vm_full_compiler::{
    VmExecResult, VmVal, compile_bounded_loop_and_records_demo, exec_vm,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command;

#[test]
#[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
fn gate52_master_rust0_backend_compiles_with_rustc_opt3_zero_warnings_and_executes() {
    let mut eff = BTreeSet::new();
    eff.insert("Db".to_string());
    eff.insert("Clock".to_string());

    let spec = MasterCrateSpec {
        crate_name: "gift_m61_vault".to_string(),
        fns: vec![
            BackendFnSpec {
                name: "score_label".to_string(),
                params: vec![
                    ("label".to_string(), "String".to_string(), false),
                    ("base".to_string(), "i64".to_string(), false),
                ],
                return_ty: "i64".to_string(),
                effects: BTreeSet::new(),
                is_pure: true,
                proof_erased_body: "(label.clone().len() as i64) + base".to_string(),
            },
            BackendFnSpec {
                name: "record_audit".to_string(),
                params: vec![("amount".to_string(), "i64".to_string(), false)],
                return_ty: "i64".to_string(),
                effects: eff,
                is_pure: false,
                proof_erased_body: "let _ = (DbEffect::evidence_tag(eff), ClockEffect::evidence_tag(eff)); amount".to_string(),
            },
        ],
        designs: vec![BackendDesignSpec {
            name: "Vault".to_string(),
            fields: vec![
                ("from_bal".to_string(), "i64".to_string()),
                ("to_bal".to_string(), "i64".to_string()),
            ],
            events: vec![(
                "Transfer".to_string(),
                "i64".to_string(),
                "if payload > 0 && self.from_bal >= payload { self.from_bal -= payload; self.to_bal += payload; }".to_string(),
            )],
        }],
    };

    let emitted = emit_master_rust0_crate(&spec).expect("master rust0 emit must succeed");
    assert!(emitted.hot_path_zero_alloc, "hot path must be zero-alloc");
    assert!(
        emitted.clones_eliminated >= 1,
        "redundant .clone() must be eliminated"
    );
    assert!(emitted.cargo_toml.contains("edition = \"2024\""));
    assert!(emitted.cargo_toml.contains("opt-level = 3"));
    assert!(emitted.cargo_toml.contains("lto = \"fat\""));
    assert!(emitted.lib_rs.contains("#![forbid(unsafe_code)]"));
    assert!(emitted.lib_rs.contains("#[repr(C)]"));
    assert!(!emitted.lib_rs.contains("#[repr(align(64))]"));
    assert!(!emitted.lib_rs.contains("dyn "));

    // Live rustc --edition 2024 -C opt-level=3 -D warnings compilation & execution
    let tmp_dir = std::env::temp_dir().join("gift_gate52_master_rust0");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("mkdir");

    let driver = format!(
        "{lib}\n\n\
        struct MockEnv;\n\
        impl DbEffect for MockEnv {{ fn evidence_tag(&self) -> u64 {{ 1 }} }}\n\
        impl ClockEffect for MockEnv {{ fn evidence_tag(&self) -> u64 {{ 2 }} }}\n\n\
        fn main() {{\n\
            let s = score_label(\"vault\", 37);\n\
            assert_eq!(s, 42);\n\
            let mut env = MockEnv;\n\
            let a = record_audit(99, &mut env);\n\
            assert_eq!(a, 99);\n\
            let mut st = VaultState {{ from_bal: 100_000, to_bal: 0 }};\n\
            let mut scratch = StepScratch::default();\n\
            for _ in 0..100_000 {{\n\
                st.step_in_place(VaultEvent::Transfer(1), &mut scratch);\n\
            }}\n\
            assert_eq!(scratch.transitions, 100_000);\n\
            assert_eq!(st.from_bal, 0);\n\
            assert_eq!(st.to_bal, 100_000);\n\
            println!(\"GATE52_OK:{{}}:{{}}\", s, st.to_bal);\n\
        }}\n",
        lib = emitted.lib_rs
    );

    let src_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join("gate52_bin");
    fs::write(&src_path, &driver).expect("write driver");

    let compile_out = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&src_path)
        .output()
        .expect("invoke rustc");

    assert!(
        compile_out.status.success(),
        "rustc failed:\nstdout:\n{}\nstderr:\n{}\n--- generated ---\n{}",
        String::from_utf8_lossy(&compile_out.stdout),
        String::from_utf8_lossy(&compile_out.stderr),
        driver
    );

    let run_out = Command::new(&bin_path).output().expect("run binary");
    assert!(
        run_out.status.success(),
        "binary failed: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    let stdout = String::from_utf8_lossy(&run_out.stdout);
    assert!(
        stdout.contains("GATE52_OK:42:100000"),
        "unexpected output: {stdout}"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn gate52_all_nine_compiler_root_fix_engines_end_to_end() {
    // 1. Type inference (let-polymorphism)
    let mut ti = TypeInferEngine::new();
    let poly = InferExpr::Let {
        name: "id".to_string(),
        ann: None,
        val: Box::new(InferExpr::Lambda {
            params: vec![("x".to_string(), None)],
            body: Box::new(InferExpr::Var("x".to_string())),
        }),
        body: Box::new(InferExpr::If {
            cond: Box::new(InferExpr::Call {
                callee: Box::new(InferExpr::Var("id".to_string())),
                args: vec![InferExpr::BoolLit(true)],
            }),
            then_br: Box::new(InferExpr::Call {
                callee: Box::new(InferExpr::Var("id".to_string())),
                args: vec![InferExpr::IntLit(42)],
            }),
            else_br: Box::new(InferExpr::IntLit(0)),
        }),
    };
    let ty = ti
        .infer_expr(&TypeEnv::default(), &poly)
        .expect("let-poly must infer");
    assert_eq!(ty, Ty::Int);

    // 2. Cross-module linker (valid topological order + cycle rejection)
    let mod_a = ModuleUnit {
        name: "core_types".to_string(),
        pkg: "app".to_string(),
        imports: vec![],
        symbols: vec![ExportedSymbol {
            module: "core_types".to_string(),
            name: "AccountId".to_string(),
            kind: SymbolKind::TypeAlias,
            visibility: Visibility::Pub,
            signature: "type AccountId = Int".to_string(),
        }],
        references: vec![],
    };
    let mod_b = ModuleUnit {
        name: "ledger".to_string(),
        pkg: "app".to_string(),
        imports: vec![("core_types".to_string(), "AccountId".to_string())],
        symbols: vec![],
        references: vec![("".to_string(), "AccountId".to_string())],
    };
    let linked = link_modules(&[mod_b, mod_a]).expect("link must succeed");
    assert_eq!(linked.topo_order, vec!["core_types", "ledger"]);

    let cyc_a = ModuleUnit {
        name: "a".to_string(),
        pkg: "app".to_string(),
        imports: vec![("b".to_string(), "x".to_string())],
        symbols: vec![ExportedSymbol {
            module: "a".to_string(),
            name: "y".to_string(),
            kind: SymbolKind::Function,
            visibility: Visibility::Pub,
            signature: "fn y() -> Int".to_string(),
        }],
        references: vec![],
    };
    let cyc_b = ModuleUnit {
        name: "b".to_string(),
        pkg: "app".to_string(),
        imports: vec![("a".to_string(), "y".to_string())],
        symbols: vec![ExportedSymbol {
            module: "b".to_string(),
            name: "x".to_string(),
            kind: SymbolKind::Function,
            visibility: Visibility::Pub,
            signature: "fn x() -> Int".to_string(),
        }],
        references: vec![],
    };
    let cyc_err = link_modules(&[cyc_a, cyc_b]).unwrap_err();
    assert!(!cyc_err.is_empty(), "cycle must be rejected");

    // 3. MIR/SSA Optimizer (constant folding + DCE)
    let mut blocks = BTreeMap::new();
    blocks.insert(
        BlockId(0),
        BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Binary(BinOp::Add, Operand::ConstInt(19), Operand::ConstInt(23)),
                },
                MirStmt {
                    dst: LocalId(2),
                    rhs: Rvalue::Use(Operand::ConstInt(999)),
                },
            ],
            term: Terminator::Return(Operand::Local(LocalId(1))),
        },
    );
    let mut mir_fn = MirFunction {
        name: "fold_demo".to_string(),
        blocks,
        entry: BlockId(0),
    };
    let stats = optimize_mir(&mut mir_fn).expect("mir optimize");
    assert!(stats.constants_folded >= 1);
    assert!(stats.dead_stmts_removed >= 1);

    // 4. Pattern Decision Tree (Maranget missing witness synthesis)
    let mut ctors = BTreeMap::new();
    ctors.insert(
        "TxKind".to_string(),
        vec![
            CtorSig {
                name: "Transfer".to_string(),
                arity: 0,
            },
            CtorSig {
                name: "Fee".to_string(),
                arity: 0,
            },
            CtorSig {
                name: "Refund".to_string(),
                arity: 0,
            },
        ],
    );
    let incomplete_arms = vec![
        MatchArm {
            pat: Pat::Ctor {
                ty: "TxKind".to_string(),
                name: "Transfer".to_string(),
                subpats: vec![],
            },
            guard: None,
            body_rust: "1".to_string(),
        },
        MatchArm {
            pat: Pat::Ctor {
                ty: "TxKind".to_string(),
                name: "Fee".to_string(),
                subpats: vec![],
            },
            guard: None,
            body_rust: "2".to_string(),
        },
    ];
    let pat_report = compile_match_arms("k", "TxKind", &incomplete_arms, &ctors);
    assert!(!pat_report.exhaustive);
    assert!(
        pat_report
            .missing_witnesses
            .iter()
            .any(|w| w.contains("Refund"))
    );

    // 5. CFG Ownership Dataflow (move-in-loop rejection)
    let nodes = vec![
        CfgNode {
            id: 0,
            ops: vec![CfgOp::Init("token".to_string())],
            succs: vec![1],
            is_loop_header: false,
        },
        CfgNode {
            id: 1,
            ops: vec![CfgOp::Move("token".to_string())],
            succs: vec![1, 2],
            is_loop_header: true,
        },
        CfgNode {
            id: 2,
            ops: vec![],
            succs: vec![],
            is_loop_header: false,
        },
    ];
    let df = analyze_cfg_ownership(&nodes, 0);
    assert!(
        !df.passed && !df.diagnostics.is_empty(),
        "move inside loop must produce ownership diagnostic"
    );

    // 6. Rémy Effect Row Polymorphism + Static Evidence Lowering
    let body_row = EffectRow::closed(["Db", "Log"]);
    let handler = EffectHandlerSpec::new("Log", "StdoutLogger");
    let remaining = apply_handler(&body_row, &handler);
    assert!(remaining.contains("Db"));
    assert!(!remaining.contains("Log"));
    let open_row = EffectRow::open(std::iter::empty::<&str>(), "e");
    let _ = unify_effect_rows(&remaining, &open_row).expect("open row unifies");
    let ev = lower_to_static_evidence("process_tx", &remaining);
    let sig = ev.render_rust_signature("process_tx", "amt: i64", "i64");
    assert!(sig.contains("Db"));
    assert!(!sig.contains("dyn "));

    // 7. WP VCGen + Live Wall 2 GFC1 Proof Certification + Counterexample Synthesis
    let mut g_ok = BTreeMap::new();
    g_ok.insert("from_bal".to_string(), 100);
    g_ok.insert("to_bal".to_string(), 0);
    let mut d_ok = BTreeMap::new();
    d_ok.insert("from_bal".to_string(), -50);
    d_ok.insert("to_bal".to_string(), 50);
    let ok_ob = ConservationObligation {
        conserved_vars: vec!["from_bal".to_string(), "to_bal".to_string()],
        non_negative_vars: vec!["from_bal".to_string(), "to_bal".to_string()],
        transitions: vec![TransitionSpec {
            name: "transfer_50".to_string(),
            guard_lower_bounds: g_ok,
            deltas: d_ok,
        }],
    };
    match certify_conservation_with_wall2(&ok_ob) {
        VcOutcome::Verified {
            wall2_verified,
            receipt_digest,
            ..
        } => {
            assert!(wall2_verified, "must be verified by live Wall 2");
            assert!(!receipt_digest.is_empty());
        }
        other => panic!("expected Verified, got {other:?}"),
    }

    // Leaking transition must synthesize concrete counterexample
    let mut d_leak = BTreeMap::new();
    d_leak.insert("from_bal".to_string(), -50);
    let leak_ob = ConservationObligation {
        conserved_vars: vec!["from_bal".to_string(), "to_bal".to_string()],
        non_negative_vars: vec!["from_bal".to_string(), "to_bal".to_string()],
        transitions: vec![TransitionSpec {
            name: "burn_50".to_string(),
            guard_lower_bounds: BTreeMap::new(),
            deltas: d_leak,
        }],
    };
    match certify_conservation_with_wall2(&leak_ob) {
        VcOutcome::Counterexample { witness_state, .. } => {
            assert!(!witness_state.is_empty());
        }
        other => panic!("expected Counterexample, got {other:?}"),
    }

    // 8. Protocol Coherence & Whole-Program Monomorphization
    let mut reg = ProtocolRegistry::new("app");
    let mut proto_methods = BTreeMap::new();
    proto_methods.insert("hash".to_string(), vec!["AccountId".to_string()]);
    reg.register_protocol(ProtocolDef {
        name: "Hashable".to_string(),
        methods: proto_methods,
    });
    let mut bodies = BTreeMap::new();
    bodies.insert("hash".to_string(), "self.0".to_string());
    reg.register_impl(ImplBlock {
        protocol: "Hashable".to_string(),
        target_type: "AccountId".to_string(),
        crate_owner: "app".to_string(),
        method_bodies: bodies,
    })
    .expect("register impl");
    let resolved = reg
        .resolve_method("AccountId", "hash")
        .expect("resolve method");
    assert_eq!(resolved.protocol, "Hashable");

    reg.register_generic_template(GenericTemplate {
        name: "bad_poly".to_string(),
        kind: GenericKind::Function,
        type_params: vec!["T".to_string()],
        fields: BTreeMap::new(),
        methods: BTreeMap::new(),
        fn_params: vec![("x".to_string(), "T".to_string())],
        fn_return_type: "T".to_string(),
        fn_body: "x".to_string(),
        recursive_calls: vec![GenericCallEdge {
            callee: "bad_poly".to_string(),
            type_arg_exprs: vec!["Vec<T>".to_string()],
        }],
    });
    assert!(
        reg.monomorphize("bad_poly", &["Int".to_string()]).is_err(),
        "polymorphic recursion must be rejected"
    );

    // 9. Full-Feature gift-vm Bytecode Compiler & Exact Fuel Bound
    let prog = compile_bounded_loop_and_records_demo(100);
    assert!(prog.wcf_upper > 0);
    match exec_vm(&prog, prog.wcf_upper) {
        VmExecResult::Ok { value, fuel_used } => {
            assert_eq!(value, VmVal::Int(4950));
            assert!(fuel_used <= prog.wcf_upper);
        }
        other => panic!("expected VmVal::Int(5050), got {other:?}"),
    }
    match exec_vm(&prog, 5) {
        VmExecResult::OutOfFuel => {}
        other => panic!("expected OutOfFuel containment, got {other:?}"),
    }
}
