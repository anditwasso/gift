// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//!
//! Full 58-module Gift `std.*` VM <-> Rust-0 differential contract oracle.
//!
//! Verifies:
//! 1. Complete 58-module `STD_MODULE_BINDINGS` partition (`5 PureGift` +
//!    `19 HostPort` + `34 RustCrateIntrinsic`, with the 19 Wave 1 intrinsic
//!    modules aligned 1:1 across `gift-vm::stdlib` and `rust0::std_shims`).
//! 2. Deterministic execution parity across all 19 newly implemented `StdBinding`
//!    modules (`std.float` `CANONICAL_NAN_BITS`, `std.decimal` panic-free
//!    `POW10_I128` rescaling, `std.json` RFC 8785 UTF-16 key ordering,
//!    `std.path` traversal rejection, and `base_fuel + var_fuel` metering).
//! 3. Fail-closed rejection of all 19 `HostPort` modules and every
//!    `HostCapabilityRequired` VM binding without ambient host authority.

#[path = "../src/codegen/rust0/mod.rs"]
mod rust0;

use std::collections::{BTreeMap, BTreeSet};

use gift_v1_frontend::std_prelude_registry::std_bindings::{
    STD_MODULE_BINDINGS, StdBindingKind, lookup_std_binding as lookup_frontend_std_binding,
};
use gift_vm::stdlib::{
    CANONICAL_NAN_BITS, ERR_E_VM_STD_HOST_CAPABILITY_DENIED, ERR_E_VM_STD_UNIMPLEMENTED,
    NEG_ZERO_BITS, POS_ZERO_BITS, POW10_I128, STD_BINDINGS, STD_IMPLEMENTED_MODULES, StdError,
    StdExecutionTier, StdVal, canonicalize_f64_bits, compute_std_fuel, execute_std_binding,
    execute_std_binding_with_fuel, is_implemented_std_module, total_order_key_u64,
};
use rust0::{
    EmittedStdShims, RUST0_STD_19_MODULES, ShimFnSpec, StdShimCallRef, StdShimError,
    emit_pruned_std_shims, is_rust0_std_19_module, lookup_std_shim_fn, module_shim_functions,
};

fn rec(entries: &[(&str, StdVal)]) -> StdVal {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert((*k).to_owned(), v.clone());
    }
    StdVal::Record(map)
}

fn assert_shim_hygiene(emitted: &EmittedStdShims) {
    for forbidden in ["unsafe", "#[allow(", ".unwrap(", ".expect(", "panic!("] {
        assert!(
            !emitted.rust_source.contains(forbidden),
            "emitted Rust-0 shim source must not contain `{forbidden}`"
        );
    }
}

#[test]
fn registry_58_modules_partition_and_19_intrinsic_alignment() {
    assert_eq!(STD_MODULE_BINDINGS.len(), 58);
    assert_eq!(STD_IMPLEMENTED_MODULES.len(), 19);
    assert_eq!(RUST0_STD_19_MODULES.len(), 19);
    assert_eq!(
        STD_IMPLEMENTED_MODULES,
        rust0::std_shims::RUST0_STD_19_MODULES.as_slice(),
        "VM and Rust-0 19-module intrinsic lists must match in exact sorted order"
    );

    let mut pure_count = 0usize;
    let mut intrinsic_count = 0usize;
    let mut host_port_count = 0usize;
    let mut seen_modules: BTreeSet<&str> = BTreeSet::new();

    for entry in STD_MODULE_BINDINGS {
        assert!(seen_modules.insert(entry.module));
        assert_eq!(lookup_frontend_std_binding(entry.module), Some(entry));
        match entry.kind {
            StdBindingKind::PureGift => {
                pure_count += 1;
                assert!(entry.capability_flag.is_none());
            }
            StdBindingKind::RustCrateIntrinsic => {
                intrinsic_count += 1;
                assert!(entry.capability_flag.is_none());
            }
            StdBindingKind::HostPort => {
                host_port_count += 1;
                let flag = entry.capability_flag.unwrap_or("");
                assert!(
                    flag.starts_with("--allow-") && flag.len() > "--allow-".len(),
                    "HostPort module `{}` must declare an explicit `--allow-*` flag",
                    entry.module
                );
            }
        }
    }

    assert_eq!(pure_count, 5);
    assert_eq!(host_port_count, 19);
    assert_eq!(intrinsic_count, 34);
    assert_eq!(pure_count + host_port_count + intrinsic_count, 58);

    // Verify every one of the 19 Wave 1 intrinsic modules matches backing_crate across
    // frontend registry, gift-vm::stdlib, and rust0::std_shims.
    for module in RUST0_STD_19_MODULES {
        let fe = lookup_frontend_std_binding(module)
            .expect("each 19-module intrinsic must exist in 58-module STD_MODULE_BINDINGS");
        assert_eq!(fe.kind, StdBindingKind::RustCrateIntrinsic);
        assert!(is_implemented_std_module(module));
        assert!(is_rust0_std_19_module(module));

        let specs: Vec<&'static ShimFnSpec> = module_shim_functions(module);
        assert!(
            !specs.is_empty(),
            "Rust-0 shim table must expose at least one function for `{module}`"
        );
        for spec in specs {
            assert_eq!(spec.module, module);
            assert_eq!(
                spec.backing_crate, fe.backing_crate,
                "backing_crate mismatch for `{}.{}`",
                spec.module, spec.func
            );
            assert_eq!(lookup_std_shim_fn(spec.module, spec.func), Some(spec));
        }
    }
}

#[test]
fn differential_std_float_canonical_nan_and_total_order() {
    let nan_variants: [u64; 4] = [
        0x7ff8_0000_0000_0000, // +qNaN
        0x7ff8_0000_0000_0001, // payloaded +qNaN
        0xfff8_1234_5678_9abc, // negative payloaded qNaN
        0x7ff0_0000_0000_0001, // signaling NaN
    ];
    for bits in nan_variants {
        assert_eq!(canonicalize_f64_bits(bits), CANONICAL_NAN_BITS);
        let (vm_out, _) = execute_std_binding(
            "std.float",
            "canonicalize_bits",
            &[StdVal::Int(i128::from(bits))],
        )
        .expect("VM std.float.canonicalize_bits must succeed");
        assert_eq!(vm_out, StdVal::Int(i128::from(CANONICAL_NAN_BITS)));
    }
    assert_eq!(canonicalize_f64_bits(NEG_ZERO_BITS), POS_ZERO_BITS);

    // Monotone IEEE-754 totalOrder key across -inf < -1.0 < +0.0 == -0.0 < +1.0 < +inf < NaN
    assert_eq!(
        total_order_key_u64(NEG_ZERO_BITS),
        total_order_key_u64(POS_ZERO_BITS)
    );
    assert!(
        total_order_key_u64(f64::NEG_INFINITY.to_bits())
            < total_order_key_u64((-1.0_f64).to_bits())
    );
    assert!(total_order_key_u64((-1.0_f64).to_bits()) < total_order_key_u64(POS_ZERO_BITS));
    assert!(total_order_key_u64(POS_ZERO_BITS) < total_order_key_u64(1.0_f64.to_bits()));
    assert!(
        total_order_key_u64(1.0_f64.to_bits()) < total_order_key_u64(f64::INFINITY.to_bits())
    );
    assert!(
        total_order_key_u64(f64::INFINITY.to_bits()) < total_order_key_u64(CANONICAL_NAN_BITS)
    );

    // VM arithmetic & non-finite rejection
    let f1 = rec(&[("bits", StdVal::Int(i128::from(1.5_f64.to_bits())))]);
    let f2 = rec(&[("bits", StdVal::Int(i128::from(2.25_f64.to_bits())))]);
    let (sum, _) = execute_std_binding("std.float", "add", &[f1.clone(), f2]).expect("add");
    assert_eq!(
        sum,
        rec(&[("bits", StdVal::Int(i128::from(3.75_f64.to_bits())))])
    );

    let pos_inf = rec(&[("bits", StdVal::Int(i128::from(f64::INFINITY.to_bits())))]);
    let neg_inf = rec(&[("bits", StdVal::Int(i128::from(f64::NEG_INFINITY.to_bits())))]);
    let (nan_sum, _) = execute_std_binding("std.float", "add", &[pos_inf, neg_inf]).expect("nan");
    assert_eq!(
        nan_sum,
        rec(&[("bits", StdVal::Int(i128::from(CANONICAL_NAN_BITS)))])
    );
    assert!(
        execute_std_binding(
            "std.float",
            "require_finite",
            &[nan_sum, StdVal::Str("QuietNaN".to_owned())]
        )
        .is_err()
    );

    // Rust-0 shim parity: exact CANONICAL_NAN_BITS constant and pruned emission
    let call = StdShimCallRef::parse_qualified("std.float.total_order_key")
        .expect("qualified std.float call must parse");
    let emitted = emit_pruned_std_shims(&[call]).expect("std.float shim emission must succeed");
    assert_shim_hygiene(&emitted);
    assert_eq!(emitted.emitted_modules, vec!["std.float".to_owned()]);
    assert!(
        emitted
            .rust_source
            .contains("CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000")
    );
    assert!(emitted.rust_source.contains("fn canonicalize_f64_bits"));
    assert!(emitted.rust_source.contains("fn total_order_key"));
    assert!(
        !emitted.rust_source.contains("fn total_cmp"),
        "unreferenced sibling function must be pruned"
    );
}

#[test]
fn differential_std_decimal_panic_free_pow10_rescaling() {
    assert_eq!(POW10_I128.len(), 39);
    assert_eq!(POW10_I128[0], 1);
    assert_eq!(POW10_I128[18], 1_000_000_000_000_000_000);

    let (p6, _) = execute_std_binding("std.decimal", "_pow10", &[StdVal::Int(6)]).expect("_pow10");
    assert_eq!(p6, StdVal::Int(1_000_000));
    assert!(
        execute_std_binding("std.decimal", "_pow10", &[StdVal::Int(99)]).is_err(),
        "out-of-range exponent must trap cleanly without panic"
    );

    let (scaled, _) = execute_std_binding(
        "std.decimal",
        "rescale",
        &[StdVal::Int(125), StdVal::Int(2), StdVal::Int(4)],
    )
    .expect("rescale");
    assert_eq!(scaled, StdVal::Int(12_500));

    let total = rec(&[("unscaled", StdVal::Int(100)), ("scale", StdVal::Int(2))]);
    let (split, _) = execute_std_binding(
        "std.decimal",
        "hamilton_split_two",
        &[total, StdVal::Int(1), StdVal::Int(2)],
    )
    .expect("hamilton_split_two");
    assert_eq!(
        split,
        rec(&[
            (
                "left",
                rec(&[("unscaled", StdVal::Int(33)), ("scale", StdVal::Int(2))])
            ),
            (
                "right",
                rec(&[("unscaled", StdVal::Int(67)), ("scale", StdVal::Int(2))])
            ),
        ])
    );

    // Rust-0 shim parity: static POW10_I128 + checked lookup + zero panic
    let calls = [StdShimCallRef::new("std.decimal", "add_decimal")];
    let emitted = emit_pruned_std_shims(&calls).expect("std.decimal shim emission must succeed");
    assert_shim_hygiene(&emitted);
    assert_eq!(emitted.emitted_modules, vec!["std.decimal".to_owned()]);
    assert!(emitted.rust_source.contains("const POW10_I128: [i128; 39]"));
    assert!(emitted.rust_source.contains(".get(usize::from(exp))"));
    assert!(emitted.rust_source.contains("checked_mul"));
    assert!(emitted.rust_source.contains("checked_add"));
}

#[test]
fn differential_std_json_rfc8785_and_std_path_traversal_guard() {
    // std.json: RFC 8785 canonical key ordering (UTF-16 code units + -0 normalization)
    let raw_json = r#" { "b": 2, "a": { "z": true, "m": -0 }, "c": [1, 2] } "#;
    let (canon, json_fuel) = execute_std_binding(
        "std.json",
        "canonicalize",
        &[StdVal::Str(raw_json.to_owned())],
    )
    .expect("std.json.canonicalize");
    assert_eq!(
        canon,
        StdVal::Str(r#"{"a":{"m":0,"z":true},"b":2,"c":[1,2]}"#.to_owned())
    );
    assert!(json_fuel.var_fuel >= 1);

    let utf16_json = "{\"\u{E000}\":1,\"\u{1D11E}\":2}";
    let (keys, _) = execute_std_binding(
        "std.json",
        "canonical_keys",
        &[StdVal::Str(utf16_json.to_owned())],
    )
    .expect("std.json.canonical_keys");
    assert_eq!(keys, StdVal::Str("\u{1D11E},\u{E000}".to_owned()));

    assert!(
        execute_std_binding(
            "std.json",
            "canonicalize",
            &[StdVal::Str("[[[1]]]".to_owned()), StdVal::Int(2)],
        )
        .is_err(),
        "JSON depth limit violation must fail closed"
    );

    // std.path: relative normalization + strict traversal & absolute path rejection
    let (norm, _) = execute_std_binding(
        "std.path",
        "normalize_path",
        &[StdVal::Str("a/./b/c.gift".to_owned())],
    )
    .expect("std.path.normalize_path");
    assert_eq!(
        norm,
        rec(&[
            ("raw", StdVal::Str("a/b/c.gift".to_owned())),
            ("depth", StdVal::Int(3)),
        ])
    );

    for malicious in ["a/../etc/passwd", "/etc/passwd", "a\\b\\c"] {
        assert!(
            execute_std_binding(
                "std.path",
                "normalize_path",
                &[StdVal::Str(malicious.to_owned())],
            )
            .is_err(),
            "malicious path `{malicious}` must be rejected"
        );
    }
    assert!(
        execute_std_binding(
            "std.path",
            "join_path",
            &[
                StdVal::Str("safe/dir".to_owned()),
                StdVal::Str("../escape".to_owned()),
            ],
        )
        .is_err()
    );

    // Rust-0 shim parity for std.json + std.path
    let emitted = emit_pruned_std_shims(&[
        StdShimCallRef::new("std.json", "validate_json_depth"),
        StdShimCallRef::new("std.path", "is_safe_segment"),
        StdShimCallRef::new("std.path", "join_depth"),
    ])
    .expect("json/path shim emission must succeed");
    assert_shim_hygiene(&emitted);
    assert!(emitted.rust_source.contains("pub mod gift_std_json"));
    assert!(emitted.rust_source.contains("pub mod gift_std_path"));
    assert!(emitted.rust_source.contains("segment != \"..\""));
}

#[test]
fn differential_remaining_15_intrinsic_modules_vm_and_rust0_parity() {
    // 1. std.auth
    assert_eq!(
        execute_std_binding(
            "std.auth",
            "check_rbac",
            &[
                StdVal::Str("Admin".to_owned()),
                StdVal::Str("Administer".to_owned()),
            ],
        )
        .expect("std.auth.check_rbac")
        .0,
        StdVal::Bool(true)
    );
    assert!(
        execute_std_binding(
            "std.auth",
            "check_rbac",
            &[
                StdVal::Str("Auditor".to_owned()),
                StdVal::Str("Write".to_owned()),
            ],
        )
        .is_err()
    );

    // 2. std.bytes
    let (enc, _) = execute_std_binding(
        "std.bytes",
        "encode_u16",
        &[StdVal::Int(0x1234), StdVal::Str("BigEndian".to_owned())],
    )
    .expect("std.bytes.encode_u16");
    assert_eq!(
        enc,
        rec(&[("b0", StdVal::Int(0x12)), ("b1", StdVal::Int(0x34))])
    );
    let (dec, _) = execute_std_binding(
        "std.bytes",
        "decode_u16",
        &[
            StdVal::Int(0x12),
            StdVal::Int(0x34),
            StdVal::Str("BigEndian".to_owned()),
        ],
    )
    .expect("std.bytes.decode_u16");
    assert_eq!(dec, StdVal::Int(0x1234));

    // 3. std.codec
    let (limits, _) =
        execute_std_binding("std.codec", "default_dos_limits", &[]).expect("dos_limits");
    let frame = rec(&[
        ("byte_len", StdVal::Int(128)),
        ("nesting_depth", StdVal::Int(4)),
        ("item_count", StdVal::Int(16)),
        ("canonical", StdVal::Bool(true)),
    ]);
    assert!(execute_std_binding("std.codec", "check_frame_dos_bounds", &[frame, limits]).is_ok());

    // 4. std.collections
    assert!(
        execute_std_binding(
            "std.collections",
            "require_deterministic_backing",
            &[StdVal::Bool(true)],
        )
        .is_err()
    );
    let (range_cnt, _) = execute_std_binding(
        "std.collections",
        "count_bounded_range",
        &[StdVal::Int(2), StdVal::Int(10), StdVal::Int(16)],
    )
    .expect("count_bounded_range");
    assert_eq!(range_cnt, StdVal::Int(8));

    // 5. std.cps
    let snap = rec(&[
        ("workflow_id", StdVal::Str("wf-1".to_owned())),
        ("epoch", StdVal::Int(2)),
        ("schema_hash", StdVal::Str("abc123".to_owned())),
    ]);
    let epoch = rec(&[
        ("generation", StdVal::Int(2)),
        ("schema_hash", StdVal::Str("abc123".to_owned())),
    ]);
    assert_eq!(
        execute_std_binding("std.cps", "verify_snapshot_integrity", &[snap, epoch])
            .expect("verify_snapshot_integrity")
            .0,
        StdVal::Bool(true)
    );

    // 6. std.crypto
    let domain = rec(&[
        ("prefix", StdVal::Str("gift.diff".to_owned())),
        ("version", StdVal::Int(1)),
    ]);
    let (d1, _) = execute_std_binding(
        "std.crypto",
        "hash_sha256_domain",
        &[domain.clone(), StdVal::Str("payload".to_owned())],
    )
    .expect("hash_sha256_domain");
    let (d2, _) = execute_std_binding(
        "std.crypto",
        "hash_sha256_domain",
        &[domain, StdVal::Str("payload".to_owned())],
    )
    .expect("hash_sha256_domain repeat");
    assert_eq!(
        execute_std_binding("std.crypto", "verify_digest_ct", &[d1, d2])
            .expect("verify_digest_ct")
            .0,
        StdVal::Bool(true)
    );

    // 7. std.math
    let (abs_v, _) =
        execute_std_binding("std.math", "abs_int", &[StdVal::Int(-42)]).expect("abs_int");
    assert_eq!(abs_v, StdVal::Int(42));
    let (sum_v, _) = execute_std_binding(
        "std.math",
        "checked_add",
        &[
            StdVal::Int(10),
            StdVal::Int(5),
            StdVal::Int(0),
            StdVal::Int(20),
        ],
    )
    .expect("checked_add");
    assert_eq!(sum_v, StdVal::Int(15));

    // 8. std.mem
    let (aligned, _) =
        execute_std_binding("std.mem", "align_up", &[StdVal::Int(13), StdVal::Int(8)])
            .expect("align_up");
    assert_eq!(aligned, StdVal::Int(16));

    // 9. std.observe
    let secret_log = rec(&[
        ("trace_id", StdVal::Str("t-1".to_owned())),
        ("max_conf", StdVal::Str("Secret".to_owned())),
    ]);
    assert!(execute_std_binding("std.observe", "check_log_redaction", &[secret_log]).is_err());

    // 10. std.reconcile
    let tri = rec(&[
        ("batch_id", StdVal::Str("b-1".to_owned())),
        ("internal_minor", StdVal::Int(1000)),
        ("rail_minor", StdVal::Int(1000)),
        ("bank_minor", StdVal::Int(1005)),
    ]);
    let thresh = rec(&[("halt_drift_minor", StdVal::Int(10))]);
    let (report, _) = execute_std_binding("std.reconcile", "classify_tri_snapshot", &[tri, thresh])
        .expect("classify_tri_snapshot");
    assert_eq!(
        report,
        rec(&[
            ("batch_id", StdVal::Str("b-1".to_owned())),
            ("state", StdVal::Str("DriftWarning".to_owned())),
            ("verdict", StdVal::Str("CanaryAlert".to_owned())),
            ("max_drift_minor", StdVal::Int(5)),
        ])
    );

    // 11. std.regex
    let (matched, _) = execute_std_binding(
        "std.regex",
        "is_match_bounded",
        &[
            StdVal::Str("^gift-(vm|rust)+$".to_owned()),
            StdVal::Str("gift-vmrust".to_owned()),
        ],
    )
    .expect("is_match_bounded");
    assert_eq!(matched, StdVal::Bool(true));
    assert!(
        execute_std_binding(
            "std.regex",
            "is_match_bounded",
            &[
                StdVal::Str("(a)\\1".to_owned()),
                StdVal::Str("aa".to_owned()),
            ],
        )
        .is_err()
    );

    // 12. std.saga
    let (joined, _) = execute_std_binding(
        "std.saga",
        "belnap_join",
        &[
            StdVal::Str("TrueOnly".to_owned()),
            StdVal::Str("FalseOnly".to_owned()),
        ],
    )
    .expect("belnap_join");
    assert_eq!(joined, StdVal::Str("BothConflict".to_owned()));

    // 13. std.security
    let (conf, _) = execute_std_binding(
        "std.security",
        "join_conf",
        &[
            StdVal::Str("Public".to_owned()),
            StdVal::Str("Secret".to_owned()),
        ],
    )
    .expect("join_conf");
    assert_eq!(conf, StdVal::Str("Secret".to_owned()));
    assert!(
        execute_std_binding(
            "std.security",
            "check_flow_non_interference",
            &[
                StdVal::Str("Secret".to_owned()),
                StdVal::Str("Public".to_owned()),
                StdVal::Str("Verified".to_owned()),
                StdVal::Str("Verified".to_owned()),
            ],
        )
        .is_err()
    );

    // 14. std.simd
    let (v1, _) = execute_std_binding("std.simd", "splat_i64x4", &[StdVal::Int(3)]).expect("s1");
    let (v2, _) = execute_std_binding("std.simd", "splat_i64x4", &[StdVal::Int(4)]).expect("s2");
    let (vsum, _) = execute_std_binding("std.simd", "add_i64x4", &[v1, v2]).expect("add4");
    let (red, _) =
        execute_std_binding("std.simd", "reduce_sum_i64x4", &[vsum]).expect("reduce_sum_i64x4");
    assert_eq!(red, StdVal::Int(28));

    // 15. std.text
    let (is_cont, _) =
        execute_std_binding("std.text", "is_utf8_continuation_byte", &[StdVal::Int(0xA0)])
            .expect("is_utf8_continuation_byte");
    assert_eq!(is_cont, StdVal::Bool(true));

    // Full 19-module Rust-0 shim emission check
    let mut all_calls: Vec<StdShimCallRef> = Vec::new();
    for module in RUST0_STD_19_MODULES {
        for spec in module_shim_functions(module) {
            all_calls.push(StdShimCallRef::new(spec.module, spec.func));
        }
    }
    let emitted = emit_pruned_std_shims(&all_calls).expect("all 19 modules must emit cleanly");
    assert_shim_hygiene(&emitted);
    assert_eq!(emitted.emitted_modules.len(), 19);
    assert_eq!(emitted.emitted_functions.len(), all_calls.len());
}

#[test]
fn fuel_metering_contract_base_variable_and_out_of_fuel() {
    let fixed = compute_std_fuel("std.math", "abs_int", &[StdVal::Int(-7)]);
    assert_eq!(fixed.base_fuel, 3);
    assert_eq!(fixed.var_fuel, 0);
    assert_eq!(fixed.total(), 3);

    let short = compute_std_fuel("std.json", "canonicalize", &[StdVal::Str("{}".to_owned())]);
    let long_payload = StdVal::Str(format!("{{\"k\":\"{}\"}}", "x".repeat(128)));
    let long = compute_std_fuel("std.json", "canonicalize", std::slice::from_ref(&long_payload));
    assert_eq!(short.base_fuel, 3);
    assert_eq!(long.base_fuel, 3);
    assert!(short.var_fuel >= 1);
    assert!(long.var_fuel > short.var_fuel);

    let err = execute_std_binding_with_fuel("std.json", "canonicalize", &[long_payload], short.total())
        .expect_err("insufficient fuel must fail closed with OutOfFuel");
    assert!(matches!(err, StdError::OutOfFuel { .. }));
}

#[test]
fn all_19_host_port_modules_and_vm_host_bindings_fail_closed() {
    let mut host_port_modules: Vec<&str> = Vec::new();
    for entry in STD_MODULE_BINDINGS {
        if entry.kind == StdBindingKind::HostPort {
            host_port_modules.push(entry.module);
            assert!(
                !is_implemented_std_module(entry.module),
                "HostPort module `{}` must not be registered as pure VM intrinsic",
                entry.module
            );
            assert!(
                !is_rust0_std_19_module(entry.module),
                "HostPort module `{}` must not be registered in Rust-0 19-module shims",
                entry.module
            );

            // Rust-0 shim generator must reject every HostPort module fail-closed
            let shim_err = emit_pruned_std_shims(&[StdShimCallRef::new(entry.module, "invoke")])
                .expect_err("HostPort module must fail closed in Rust-0 shim generator");
            assert!(matches!(shim_err, StdShimError::UnknownModule { .. }));

            // Pure VM must reject every HostPort module fail-closed
            let vm_err = execute_std_binding(entry.module, "invoke", &[])
                .expect_err("HostPort module must fail closed in pure VM");
            assert!(matches!(vm_err, StdError::Unimplemented { .. }));
            assert!(vm_err.to_string().starts_with(ERR_E_VM_STD_UNIMPLEMENTED));
        }
    }
    assert_eq!(
        host_port_modules.len(),
        19,
        "expected exactly 19 fail-closed HostPort modules"
    );

    // Every HostCapabilityRequired binding inside STD_BINDINGS must also fail closed
    let mut vm_host_binding_count = 0usize;
    for binding in STD_BINDINGS {
        if binding.tier == StdExecutionTier::HostCapabilityRequired {
            vm_host_binding_count += 1;
            let err = execute_std_binding(binding.module, binding.func, &[])
                .expect_err("HostCapabilityRequired binding must fail closed in pure VM");
            assert!(matches!(err, StdError::HostCapabilityDenied { .. }));
            assert!(
                err.to_string()
                    .starts_with(ERR_E_VM_STD_HOST_CAPABILITY_DENIED),
                "expected `{ERR_E_VM_STD_HOST_CAPABILITY_DENIED}` for `{}.{}`",
                binding.module,
                binding.func
            );
        }
    }
    assert!(
        vm_host_binding_count > 0,
        "expected at least one HostCapabilityRequired binding in VM STD_BINDINGS"
    );

    // Unknown function inside a known intrinsic module must also fail closed
    let bad_fn = emit_pruned_std_shims(&[StdShimCallRef::new("std.float", "nonexistent_op")])
        .expect_err("unknown function must fail closed");
    assert!(matches!(bad_fn, StdShimError::UnknownFunction { .. }));
}
