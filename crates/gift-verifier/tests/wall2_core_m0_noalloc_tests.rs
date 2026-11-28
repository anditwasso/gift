// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

const ERR_E_W2_HEAP_ALLOC: &str = "E-W2-HEAP-ALLOC";

use gift_verifier::rust0_ast_verifier::{Rust0Config, verify_rust0_source};

#[test]
fn strict_core_m0_accepts_zero_alloc_stack_code() {
    let src = r#"
        pub fn step(x: u64, y: u64) -> u64 {
            let mut buf: [u8; 64] = [0u8; 64];
            let v = match buf.get(0) { Some(b) => *b as u64, None => 0 };
            x.saturating_add(y).saturating_add(v)
        }
    "#;
    assert!(verify_rust0_source(src, Rust0Config::strict_core_m0()).is_ok());
}

#[test]
fn strict_core_m0_rejects_heap_alloc_constructors_and_methods() {
    for bad in [
        "pub fn f() { let _v: Vec<u8> = Vec::new(); }",
        "pub fn f() { let _v: Vec<u8> = Vec::with_capacity(16); }",
        "pub fn f(x: u64) -> Box<u64> { Box::new(x) }",
        r#"pub fn f() -> String { String::from("x") }"#,
        "pub fn f() -> String { String::new() }",
        "pub fn f(x: u64) -> String { x.to_string() }",
        "pub fn f(s: &str) -> String { s.to_owned() }",
    ] {
        let err = verify_rust0_source(bad, Rust0Config::strict_core_m0()).unwrap_err();
        assert!(
            err.iter().any(|v| v.code == ERR_E_W2_HEAP_ALLOC),
            "expected E-W2-HEAP-ALLOC for `{bad}`, got {err:?}"
        );
    }
}
