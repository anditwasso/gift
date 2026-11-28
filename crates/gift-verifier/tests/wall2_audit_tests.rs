// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
use gift_verifier::gfc1_cert::{
    BindingInputs, CertError, FLAG_STRICT_NO_ASSUMED, GFC1_VERSION_V2, Gfc1Header, Gfc1Meta,
    Gfc1V2Cert, OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE, OPCODE_FARKAS, OPCODE_RUP,
    hash_binary_artifact_blake3, hash_gift_source_blake3, hash_rust0_artifact_sha256,
};
use gift_verifier::rust0_ast_verifier::{
    CORE_M0_MAX_STACK_BYTES, Rust0Config, verify_rust0_source,
};
use gift_verifier::{Wall2Error, verify_wall2_bundle};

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
            gift_src_blake3: hash_gift_source_blake3(gift_src),
            rust0_ast_sha256: hash_rust0_artifact_sha256(rs_src),
            vc_sha256: [0xAB; 32],
            target_bin_blake3: hash_binary_artifact_blake3(bin),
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
    // 单函数超 16 KiB
    let big_local = "pub fn blow_stack() -> u8 { let buf: [u8; 16385] = [0u8; 16385]; 0 }";
    let errs = verify_rust0_source(big_local, Rust0Config::default()).unwrap_err();
    assert!(errs.iter().any(|e| e.code == "E-W2-STACK-OVERFLOW"));

    // 传递调用链合并超 16 KiB（9 KiB + 9 KiB = 18 KiB > 16 KiB）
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

    // 2. 源码 BLAKE3 不匹配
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

    // 4. 二进制产物 BLAKE3 不匹配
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
