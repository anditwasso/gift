// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
use gift_verifier::gfc1_cert::{
    BindingInputs, CertError, FLAG_STRICT_NO_ASSUMED, GFC1_TRAILER_LEN, GFC1_VERSION_V2,
    Gfc1Header, Gfc1Meta, Gfc1Opcode, Gfc1ProofStep, Gfc1V2Cert, OPCODE_ASSUMED_TRUSTED,
    OPCODE_EMPTY_CLAUSE, OPCODE_FARKAS, OPCODE_RUP, compute_cert_digest_sha256,
    hash_binary_artifact_sha256, hash_cert_bytes_sha256, hash_gift_source_sha256,
    hash_rust0_artifact_sha256, verify_gfc1_v2_steps,
};
use gift_verifier::rust0_ast_verifier::{
    CORE_M0_MAX_STACK_BYTES, Rust0Config, TargetStackPolicy, verify_rust0_source,
};
use gift_verifier::{Wall2Error, verify_wall2_bundle, verify_wall2_bundle_with_receipt};

const VALID_RUST0_LEDGER: &str = r#"
pub struct Ledger {
    pub alice: i64,
    pub bob: i64,
}


pub enum TransferErr {
    NegativeAmount,
    InsufficientFunds,
    Overflow,
}


pub fn transfer(state: Ledger, amount: i64) -> Result<Ledger, TransferErr> {
    if amount < 0 {
        return Err(TransferErr::NegativeAmount);
    }
    if state.alice < amount {
        return Err(TransferErr::InsufficientFunds);
    }
    let next_alice = match state.alice.checked_sub(amount) {
        Some(v) => v,
        None => return Err(TransferErr::Overflow),
    };
    let next_bob = match state.bob.checked_add(amount) {
        Some(v) => v,
        None => return Err(TransferErr::Overflow),
    };
    Ok(Ledger {
        alice: next_alice,
        bob: next_bob,
    })
}


pub fn safe_lookup(xs: &[u64], idx: usize) -> u64 {
    match xs.get(idx) {
        Some(v) => *v,
        None => 0,
    }
}


pub fn is_valid_code(code: u8) -> bool {
    matches!(code, 1 | 2 | 3)
}
"#;

fn make_valid_cert(gift_src: &[u8], rs_src: &[u8], bin: &[u8], opcodes: Vec<u8>) -> Gfc1V2Cert {
    Gfc1V2Cert {
        header: Gfc1Header {
            version: GFC1_VERSION_V2,
            flags: FLAG_STRICT_NO_ASSUMED,
            total_len: 0,
            section_count: 0,
            gift_src_sha256: hash_gift_source_sha256(gift_src),
            rust0_ast_sha256: hash_rust0_artifact_sha256(rs_src),
            vc_sha256: [0xAB; 32],
            target_bin_sha256: hash_binary_artifact_sha256(bin),
        },
        meta: Gfc1Meta {
            module_name: "ledger_m0".to_owned(),
            fn_symbol: "transfer".to_owned(),
            compiler_version: "giftc-1.0.0".to_owned(),
            max_stack_bytes: 512,
        },
        proof_opcodes: opcodes,
        witness_bytes: None,
    }
}

fn resign_gfc1_v2(raw: &[u8]) -> Vec<u8> {
    let body_len = raw.len().saturating_sub(GFC1_TRAILER_LEN);
    let body = raw.get(..body_len).unwrap_or_default();
    let digest = compute_cert_digest_sha256(body);
    let mut out = Vec::with_capacity(body.len() + GFC1_TRAILER_LEN);
    out.extend_from_slice(body);
    out.extend_from_slice(&digest);
    out
}

// ---------- 正例测试 ----------

#[test]
fn pos_valid_rust0_and_gfc1_v2_full_bundle_passes() {
    let gift_src = b"fn transfer(alice: i64, bob: i64, amt: i64) -> i64 { alice - amt }";
    let fake_bin = b"\x7fELF_GIFT_CORE_M0_BINARY";
    let cert = make_valid_cert(
        gift_src,
        VALID_RUST0_LEDGER.as_bytes(),
        fake_bin,
        vec![OPCODE_RUP, OPCODE_FARKAS, OPCODE_EMPTY_CLAUSE],
    );
    let raw = cert.encode().expect("encode must succeed");

    let report = verify_wall2_bundle(
        VALID_RUST0_LEDGER,
        Rust0Config::default(),
        Some(&raw),
        Some(gift_src),
        Some(fake_bin),
        true,
    )
    .expect("valid bundle must pass Wall 2");

    assert_eq!(report.verified_functions, 3);
    assert!(report.max_estimated_stack_bytes <= CORE_M0_MAX_STACK_BYTES);
    assert!(report.cert_verified);
    assert_eq!(report.fn_symbol.as_deref(), Some("transfer"));
}

// ---------- 反例测试：Rust-0 AST 子集 ----------

#[test]
fn neg_rejects_all_unsafe_forms() {
    let cases = [
        "pub fn f() { unsafe { let _x = 1; } }",
        "pub unsafe fn f() -> u32 { 1 }",
        "pub unsafe trait T {}",
        "pub struct S; unsafe impl Send for S {}",
        r#"extern "C" { fn exit(code: i32); }"#,
        "#[unsafe(no_mangle)] pub fn f() {}",
        "static mut G: u32 = 0;",
    ];
    for src in cases {
        let errs = verify_rust0_source(src, Rust0Config::default())
            .expect_err("unsafe construct must be rejected");
        assert!(
            errs.iter().any(|e| e.code == "E-W2-UNSAFE"),
            "expected E-W2-UNSAFE for `{src}`, got {errs:?}"
        );
    }
}

#[test]
fn neg_rejects_macro_definitions_and_non_whitelisted_macros() {
    let def_src = "macro_rules! sneaky { () => {}; } pub fn f() {}";
    let errs = verify_rust0_source(def_src, Rust0Config::default()).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E-W2-MACRO"));

    for bad_call in [
        "pub fn f() { panic!(\"boom\"); }",
        "pub fn f() { let _v = vec![1, 2, 3]; }",
        "pub fn f() { println!(\"hi\"); }",
    ] {
        let errs = verify_rust0_source(bad_call, Rust0Config::default()).unwrap_err();
        assert!(
            errs.iter().any(|e| e.code == "E-W2-MACRO"),
            "expected E-W2-MACRO for `{bad_call}`, got {errs:?}"
        );
    }
}

#[test]
fn neg_rejects_explicit_lifetime_dyn_hashmap_async() {
    let cases = [
        ("pub fn f<'a>(x: &'a u64) -> &'a u64 { x }", "E-W2-LIFETIME"),
        (
            "pub fn f(x: &dyn core::fmt::Debug) { let _ = x; }",
            "E-W2-DYN",
        ),
        (
            "use std::collections::HashMap; pub fn f() {}",
            "E-W2-HASH-COLL",
        ),
        (
            "pub fn f() { let _s: std::collections::HashSet<u32>; }",
            "E-W2-HASH-COLL",
        ),
        ("pub async fn f() -> u32 { 1 }", "E-W2-ASYNC"),
        ("pub fn f() { let _fut = async { 1 }; }", "E-W2-ASYNC"),
    ];
    for (src, expected_code) in cases {
        let errs = verify_rust0_source(src, Rust0Config::default()).unwrap_err();
        assert!(
            errs.iter().any(|e| e.code == expected_code),
            "expected {expected_code} for `{src}`, got {errs:?}"
        );
    }
}

#[test]
fn neg_rejects_slice_indexing_and_unwrap_expect() {
    let idx_src = "pub fn f(xs: &[u64], i: usize) -> u64 { xs[i] }";
    let errs = verify_rust0_source(idx_src, Rust0Config::default()).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E-W2-INDEX"));

    for src in [
        "pub fn f(x: Option<u64>) -> u64 { x.unwrap() }",
        "pub fn f(x: Option<u64>) -> u64 { x.expect(\"missing\") }",
    ] {
        let errs = verify_rust0_source(src, Rust0Config::default()).unwrap_err();
        assert!(errs.iter().any(|e| e.code == "E-W2-PANIC-CALL"));
    }
}

#[test]
fn neg_rejects_stack_frame_overflow_and_recursion() {
    // 单函数超默认 embedded_core_m0 派生上限 (64 KiB / 4 = 16 KiB)
    let big_local = "pub fn blow_stack() -> u8 { let buf: [u8; 16385] = [0u8; 16385]; 0 }";
    let errs = verify_rust0_source(big_local, Rust0Config::default()).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E-W2-STACK-OVERFLOW"));

    // 传递调用链合并超默认 16 KiB（9 KiB + 9 KiB = 18 KiB > 16 KiB）
    let chain = r#"
        pub fn leaf() -> u8 { let _a: [u8; 9000] = [0u8; 9000]; 0 }
        pub fn root() -> u8 { let _b: [u8; 9000] = [0u8; 9000]; leaf() }
    "#;
    let errs = verify_rust0_source(chain, Rust0Config::default()).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E-W2-STACK-OVERFLOW"));

    // 直接递归导致无界栈
    let rec = "pub fn fact(n: u64) -> u64 { if n == 0 { 1 } else { fact(n - 1) } }";
    let errs = verify_rust0_source(rec, Rust0Config::default()).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E-W2-RECURSION"));
}

// ---------- 反例测试：GFC1 v2 字节级证书与哈希绑定 ----------

#[test]
fn neg_gfc1_v2_tampered_digest_and_hash_binding_rejected() {
    let gift_src = b"fn f() -> i64 { 42 }";
    let rs_src = b"pub fn f() -> i64 { 42 }";
    let bin = b"BINARY_V1";
    let cert = make_valid_cert(gift_src, rs_src, bin, vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE]);
    let raw = cert.encode().expect("encode");

    // 1. 篡改任意 1 bit -> 尾部 SHA-256 摘要校验失败
    let mut tampered = raw.clone();
    tampered[20] ^= 0x01;
    assert_eq!(
        Gfc1V2Cert::parse_and_verify(&tampered, true),
        Err(CertError::BadCertDigest)
    );

    // 2. 源码 SHA-256 不匹配
    let parsed = Gfc1V2Cert::parse_and_verify(&raw, true).expect("parse");
    assert_eq!(
        parsed.verify_bindings(&BindingInputs {
            gift_src: Some(b"fn f() -> i64 { 43 }"),
            rust0_src: Some(rs_src),
            target_bin: Some(bin),
        }),
        Err(CertError::GiftSourceHashMismatch)
    );

    // 3. Rust-0 SHA-256 不匹配
    assert_eq!(
        parsed.verify_bindings(&BindingInputs {
            gift_src: Some(gift_src),
            rust0_src: Some(b"pub fn f() -> i64 { 99 }"),
            target_bin: Some(bin),
        }),
        Err(CertError::Rust0ArtifactHashMismatch)
    );

    // 4. 二进制产物 SHA-256 不匹配
    assert_eq!(
        parsed.verify_bindings(&BindingInputs {
            gift_src: Some(gift_src),
            rust0_src: Some(rs_src),
            target_bin: Some(b"BINARY_TAMPERED"),
        }),
        Err(CertError::TargetBinaryHashMismatch)
    );
}

#[test]
fn neg_gfc1_v2_rejects_assumed_opcode_in_strict_mode_and_bad_magic() {
    let gift_src = b"fn f() -> i64 { 1 }";
    let rs_src = b"pub fn f() -> i64 { 1 }";
    let bin = b"BIN";
    let mut cert = make_valid_cert(
        gift_src,
        rs_src,
        bin,
        vec![OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE],
    );
    cert.header.flags = 0; // 未置位头标志，由 --strict 强制拦截
    let raw = cert.encode().expect("encode");

    assert_eq!(
        Gfc1V2Cert::parse_and_verify(&raw, true),
        Err(CertError::AssumedStepRejectedInStrictMode)
    );
    assert!(Gfc1V2Cert::parse_and_verify(&raw, false).is_ok());

    // 端到端 bundle 入口同样拒绝
    let res = verify_wall2_bundle(
        "pub fn f() -> i64 { 1 }",
        Rust0Config::default(),
        Some(&raw),
        Some(gift_src),
        Some(bin),
        true,
    );
    assert_eq!(
        res,
        Err(Wall2Error::Cert(CertError::AssumedStepRejectedInStrictMode))
    );
}

// ---------- Batch 1 Task 7: GFC1 v2 完整 22 操作码、TargetStackPolicy 与 Wall2VerifiedReceipt ----------

#[test]
fn pos_gfc1_v2_covers_all_22_canonical_opcodes_in_linear_pass() {
    assert_eq!(Gfc1Opcode::ALL_22.len(), 22);

    let gift_src = b"fn transfer(alice: i64, bob: i64, amt: i64) -> i64 { alice - amt }";
    let fake_bin = b"\x7fELF_GIFT_CORE_M0_BINARY";
    let cert = make_valid_cert(gift_src, VALID_RUST0_LEDGER.as_bytes(), fake_bin, vec![]);

    // 21 strict canonical opcodes (0x01..=0x09, 0x0A..=0x0B, 0x10..=0x19) in a single valid DAG
    let strict_steps = vec![
        Gfc1ProofStep { step_id: 0, opcode: Gfc1Opcode::Input, premises: vec![], payload: b"in0".to_vec() },
        Gfc1ProofStep { step_id: 1, opcode: Gfc1Opcode::Input, premises: vec![], payload: b"in1".to_vec() },
        Gfc1ProofStep { step_id: 2, opcode: Gfc1Opcode::Rup, premises: vec![0, 1], payload: vec![0x01] },
        Gfc1ProofStep { step_id: 3, opcode: Gfc1Opcode::Congruence, premises: vec![0], payload: vec![] },
        Gfc1ProofStep { step_id: 4, opcode: Gfc1Opcode::Transitivity, premises: vec![0, 1], payload: vec![] },
        Gfc1ProofStep { step_id: 5, opcode: Gfc1Opcode::Symmetry, premises: vec![4], payload: vec![] },
        Gfc1ProofStep { step_id: 6, opcode: Gfc1Opcode::Farkas, premises: vec![0, 1], payload: vec![1, 1] },
        Gfc1ProofStep { step_id: 7, opcode: Gfc1Opcode::OptExhaust, premises: vec![2], payload: vec![] },
        Gfc1ProofStep { step_id: 8, opcode: Gfc1Opcode::CollBounds, premises: vec![6], payload: vec![] },
        Gfc1ProofStep { step_id: 9, opcode: Gfc1Opcode::ArithChecked, premises: vec![6], payload: vec![] },
        Gfc1ProofStep { step_id: 10, opcode: Gfc1Opcode::PolyCone, premises: vec![6, 9], payload: vec![2] },
        Gfc1ProofStep { step_id: 11, opcode: Gfc1Opcode::IntervalCert, premises: vec![10], payload: vec![0, 10] },
        Gfc1ProofStep { step_id: 12, opcode: Gfc1Opcode::MapEmpty, premises: vec![], payload: vec![] },
        Gfc1ProofStep { step_id: 13, opcode: Gfc1Opcode::MapRoW, premises: vec![12], payload: vec![] },
        Gfc1ProofStep { step_id: 14, opcode: Gfc1Opcode::MapDel, premises: vec![13], payload: vec![] },
        Gfc1ProofStep { step_id: 15, opcode: Gfc1Opcode::MapDelta, premises: vec![13, 14], payload: vec![] },
        Gfc1ProofStep { step_id: 16, opcode: Gfc1Opcode::SetAx, premises: vec![0], payload: vec![] },
        Gfc1ProofStep { step_id: 17, opcode: Gfc1Opcode::VecPushPop, premises: vec![8], payload: vec![] },
        Gfc1ProofStep { step_id: 18, opcode: Gfc1Opcode::VecSet, premises: vec![17], payload: vec![] },
        Gfc1ProofStep { step_id: 19, opcode: Gfc1Opcode::SliceBound, premises: vec![8, 18], payload: vec![] },
        Gfc1ProofStep { step_id: 20, opcode: Gfc1Opcode::DetOrder, premises: vec![15], payload: vec![] },
        Gfc1ProofStep { step_id: 21, opcode: Gfc1Opcode::SlabUndoInv, premises: vec![20], payload: vec![] },
    ];

    let stats = verify_gfc1_v2_steps(&strict_steps, true).expect("all 21 strict opcodes must verify");
    assert_eq!(stats.step_count, 22);
    assert_eq!(stats.dev_hole_count, 0);

    let raw = cert
        .encode_structured(&strict_steps)
        .expect("structured encode must succeed");
    let (parsed, decoded_steps) =
        Gfc1V2Cert::parse_and_verify_structured(&raw, true).expect("strict parse must pass");
    assert_eq!(decoded_steps, strict_steps);
    assert_eq!(parsed.proof_opcodes.len(), strict_steps.len());

    // 22nd opcode: DevHole (0xFF) allowed only in non-strict mode when header strict flag is unset
    let mut non_strict_cert = cert;
    non_strict_cert.header.flags = 0;
    let mut with_dev_hole = strict_steps;
    with_dev_hole.push(Gfc1ProofStep {
        step_id: 22,
        opcode: Gfc1Opcode::DevHole,
        premises: vec![21],
        payload: b"dev".to_vec(),
    });
    let raw_dev = non_strict_cert
        .encode_structured(&with_dev_hole)
        .expect("dev encode must succeed");
    let (_, decoded_dev) = Gfc1V2Cert::parse_and_verify_structured(&raw_dev, false)
        .expect("non-strict DevHole must pass");
    assert_eq!(decoded_dev.len(), 23);
    assert_eq!(
        Gfc1V2Cert::parse_and_verify_structured(&raw_dev, true),
        Err(CertError::AssumedStepRejectedInStrictMode)
    );
}

#[test]
fn neg_gfc1_v2_rejects_zero_and_undefined_opcodes_fail_closed() {
    for bad in [0x00u8, 0x0C, 0x0F, 0x1A, 0x42, 0xFE] {
        assert_eq!(Gfc1Opcode::from_u8(bad), Err(CertError::InvalidOpcode(bad)));
    }

    let gift_src = b"fn f() -> i64 { 1 }";
    let rs_src = b"pub fn f() -> i64 { 1 }";
    let bin = b"BIN";
    let cert = make_valid_cert(gift_src, rs_src, bin, vec![]);
    let steps = vec![Gfc1ProofStep {
        step_id: 0,
        opcode: Gfc1Opcode::Input,
        premises: vec![],
        payload: vec![],
    }];
    let raw = cert.encode_structured(&steps).expect("encode structured");

    // Structured section ends right before the 32-byte trailer:
    // [count: u32][step_id: u32][opcode: u8][premise_count: u16][payload_len: u16] = 13 bytes
    let opcode_pos = raw.len() - GFC1_TRAILER_LEN - 5;
    assert_eq!(raw[opcode_pos], Gfc1Opcode::Input.as_u8());

    let mut forged_zero = raw.clone();
    forged_zero[opcode_pos] = 0x00;
    let forged_zero = resign_gfc1_v2(&forged_zero);
    assert_eq!(
        Gfc1V2Cert::parse_and_verify(&forged_zero, true),
        Err(CertError::InvalidOpcode(0x00))
    );

    let mut forged_undef = raw;
    forged_undef[opcode_pos] = 0x0E;
    let forged_undef = resign_gfc1_v2(&forged_undef);
    assert_eq!(
        Gfc1V2Cert::parse_and_verify(&forged_undef, true),
        Err(CertError::InvalidOpcode(0x0E))
    );
}

#[test]
fn neg_gfc1_v2_rejects_cyclic_forward_premises_and_invalid_arity() {
    let gift_src = b"fn f() -> i64 { 1 }";
    let rs_src = b"pub fn f() -> i64 { 1 }";
    let bin = b"BIN";
    let cert = make_valid_cert(gift_src, rs_src, bin, vec![]);

    // Self-reference (step 1 references step 1)
    let self_cycle = vec![
        Gfc1ProofStep { step_id: 0, opcode: Gfc1Opcode::Input, premises: vec![], payload: vec![] },
        Gfc1ProofStep { step_id: 1, opcode: Gfc1Opcode::Rup, premises: vec![1], payload: vec![] },
    ];
    let raw_self = cert.encode_structured(&self_cycle).expect("encode");
    assert_eq!(
        Gfc1V2Cert::parse_and_verify(&raw_self, true),
        Err(CertError::CyclicOrForwardPremise {
            step_id: 1,
            premise_id: 1,
        })
    );

    // Forward/cyclic reference (step 1 references step 2)
    let forward_cycle = vec![
        Gfc1ProofStep { step_id: 0, opcode: Gfc1Opcode::Input, premises: vec![], payload: vec![] },
        Gfc1ProofStep { step_id: 1, opcode: Gfc1Opcode::Rup, premises: vec![2], payload: vec![] },
        Gfc1ProofStep { step_id: 2, opcode: Gfc1Opcode::Rup, premises: vec![1], payload: vec![] },
    ];
    let raw_fwd = cert.encode_structured(&forward_cycle).expect("encode");
    assert_eq!(
        Gfc1V2Cert::parse_and_verify(&raw_fwd, true),
        Err(CertError::CyclicOrForwardPremise {
            step_id: 1,
            premise_id: 2,
        })
    );

    // Invalid arity: Transitivity requires >= 2 premises
    let bad_arity = vec![
        Gfc1ProofStep { step_id: 0, opcode: Gfc1Opcode::Input, premises: vec![], payload: vec![] },
        Gfc1ProofStep {
            step_id: 1,
            opcode: Gfc1Opcode::Transitivity,
            premises: vec![0],
            payload: vec![],
        },
    ];
    let raw_arity = cert.encode_structured(&bad_arity).expect("encode");
    assert!(matches!(
        Gfc1V2Cert::parse_and_verify(&raw_arity, true),
        Err(CertError::InvalidPremiseArity {
            step_id: 1,
            opcode: 0x04,
            count: 1,
            min: 2,
            ..
        })
    ));
}

#[test]
fn neg_target_stack_policy_class1_law_and_parameterized_budget() {
    let default_policy = TargetStackPolicy::embedded_core_m0();
    assert_eq!(default_policy.effective_max_stack_bytes(), Ok(16 * 1024));

    // Class 1 relational law violation: configured_max > thread_stack / 4
    let bad_policy = TargetStackPolicy::new(64 * 1024, Some(16 * 1024 + 1));
    assert!(bad_policy.effective_max_stack_bytes().is_err());

    let errs = verify_rust0_source(
        "pub fn ok() -> u64 { 1 }",
        Rust0Config::with_stack_policy(bad_policy, true),
    )
    .expect_err("Class 1 stack law violation must be rejected");
    assert!(errs.iter().any(|e| e.code == "E-LIMIT-STACK-LAW"));

    // Larger target thread stack (128 KiB -> 32 KiB derived limit) accepts a 20 KiB frame
    // that fails under the default embedded_core_m0 (16 KiB) policy.
    let frame_20k = "pub fn big_target_fn() -> u8 { let _buf: [u8; 20480] = [0u8; 20480]; 0 }";
    assert!(verify_rust0_source(frame_20k, Rust0Config::strict_core_m0()).is_err());

    let server_policy = TargetStackPolicy::new(128 * 1024, Some(32 * 1024));
    let report = verify_rust0_source(frame_20k, Rust0Config::with_stack_policy(server_policy, true))
        .expect("20 KiB frame must pass under 128 KiB / 4 = 32 KiB target policy");
    assert!(report.max_call_chain_stack_bytes > CORE_M0_MAX_STACK_BYTES);
    assert!(report.max_call_chain_stack_bytes <= 32 * 1024);
}

#[test]
fn pos_wall2_verified_receipt_binds_source_cert_policy_and_result() {
    let gift_src = b"fn transfer(alice: i64, bob: i64, amt: i64) -> i64 { alice - amt }";
    let fake_bin = b"\x7fELF_GIFT_CORE_M0_BINARY";
    let cert = make_valid_cert(gift_src, VALID_RUST0_LEDGER.as_bytes(), fake_bin, vec![]);
    let steps = vec![
        Gfc1ProofStep { step_id: 0, opcode: Gfc1Opcode::Input, premises: vec![], payload: vec![] },
        Gfc1ProofStep { step_id: 1, opcode: Gfc1Opcode::ArithChecked, premises: vec![0], payload: vec![] },
    ];
    let raw = cert.encode_structured(&steps).expect("encode structured");

    let custom_policy = TargetStackPolicy::new(128 * 1024, Some(32 * 1024));
    let cfg = Rust0Config::with_stack_policy(custom_policy, true);
    let (report, receipt) = verify_wall2_bundle_with_receipt(
        VALID_RUST0_LEDGER,
        cfg,
        Some(&raw),
        Some(gift_src),
        Some(fake_bin),
        true,
    )
    .expect("bundle verification with receipt must pass");

    assert_eq!(
        receipt.rust0_src_sha256(),
        &hash_rust0_artifact_sha256(VALID_RUST0_LEDGER.as_bytes())
    );
    assert_eq!(
        receipt.gift_src_sha256(),
        Some(&hash_gift_source_sha256(gift_src))
    );
    assert_eq!(receipt.cert_sha256(), Some(&hash_cert_bytes_sha256(&raw)));
    assert_eq!(receipt.target_stack_policy(), custom_policy);
    assert_eq!(receipt.effective_max_stack_bytes(), 32 * 1024);
    assert_eq!(receipt.verified_functions(), report.verified_functions);
    assert_eq!(
        receipt.max_estimated_stack_bytes(),
        report.max_estimated_stack_bytes
    );
    assert!(receipt.cert_verified());
    assert!(receipt.strict_mode());
    assert_eq!(receipt.fn_symbol(), Some("transfer"));

    let digest1 = receipt.receipt_digest_sha256();
    let digest2 = receipt.receipt_digest_sha256();
    assert_eq!(digest1, digest2);
    assert_ne!(digest1, [0u8; 32]);
}
