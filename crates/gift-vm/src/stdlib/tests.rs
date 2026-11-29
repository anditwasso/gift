// SPDX-License-Identifier: MPL-2.0
//! Deterministic execution unit tests covering all 19 `RustCrateIntrinsic`
//! standard-library modules, unified `StdBinding` table invariants, fuel
//! accounting (`base_fuel = 2 + arity` + `var_fuel`), `CANONICAL_NAN_BITS`,
//! `POW10_I128`, RFC 8785 JSON key ordering, path traversal rejection, and
//! fail-closed host-capability boundaries.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    CANONICAL_NAN_BITS, ERR_E_VM_STD_HOST_CAPABILITY_DENIED, ERR_E_VM_STD_UNIMPLEMENTED,
    NEG_ZERO_BITS, POS_ZERO_BITS, POW10_I128, STD_BINDINGS, STD_IMPLEMENTED_MODULES, StdError,
    StdExecutionTier, StdVal, canonicalize_f64_bits, compute_std_fuel, execute_std_binding,
    execute_std_binding_with_fuel, is_implemented_std_module, lookup_std_binding,
};

fn rec(entries: &[(&str, StdVal)]) -> StdVal {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert((*k).to_string(), v.clone());
    }
    StdVal::Record(map)
}

#[test]
fn std_bindings_table_is_sorted_unique_and_covers_all_19_modules() {
    assert_eq!(STD_IMPLEMENTED_MODULES.len(), 19);

    for pair in STD_IMPLEMENTED_MODULES.windows(2) {
        if let [prev, next] = pair {
            assert!(
                prev < next,
                "STD_IMPLEMENTED_MODULES must be strictly sorted: `{prev}` < `{next}`"
            );
        }
    }

    let mut seen_pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut pure_modules: BTreeSet<&str> = BTreeSet::new();

    for binding in STD_BINDINGS {
        assert!(
            is_implemented_std_module(binding.module),
            "binding module `{}` missing from STD_IMPLEMENTED_MODULES",
            binding.module
        );
        assert!(
            binding.min_arity <= binding.max_arity,
            "invalid arity range for `{}.{}`",
            binding.module,
            binding.func
        );
        assert!(
            seen_pairs.insert((binding.module, binding.func)),
            "duplicate binding `{}.{}`",
            binding.module,
            binding.func
        );
        assert_eq!(
            lookup_std_binding(binding.module, binding.func),
            Some(binding),
            "binary search lookup failed for `{}.{}`",
            binding.module,
            binding.func
        );
        if binding.tier == StdExecutionTier::PureIntrinsic {
            pure_modules.insert(binding.module);
        }
    }

    for pair in STD_BINDINGS.windows(2) {
        if let [prev, next] = pair {
            assert!(
                (prev.module, prev.func) < (next.module, next.func),
                "STD_BINDINGS must be strictly sorted: (`{}`, `{}`) < (`{}`, `{}`)",
                prev.module,
                prev.func,
                next.module,
                next.func
            );
        }
    }

    assert_eq!(
        pure_modules.len(),
        19,
        "every one of the 19 modules must have at least one PureIntrinsic binding"
    );
}

#[test]
fn unified_fuel_model_base_and_variable_length_metering() {
    // Fixed-cost op: base_fuel = 2 + arity, var_fuel = 0
    let fixed_cost = compute_std_fuel("std.math", "abs_int", &[StdVal::Int(-42)]);
    assert_eq!(fixed_cost.base_fuel, 3);
    assert_eq!(fixed_cost.var_fuel, 0);
    assert_eq!(fixed_cost.total(), 3);

    // Variable-cost op: scales monotonically with input length
    let short = compute_std_fuel("std.json", "canonicalize", &[StdVal::Str("{}".to_string())]);
    let long = compute_std_fuel(
        "std.json",
        "canonicalize",
        &[StdVal::Str(format!("{{\"k\":\"{}\"}}", "a".repeat(128)))],
    );
    assert_eq!(short.base_fuel, 3);
    assert_eq!(long.base_fuel, 3);
    assert!(short.var_fuel >= 1);
    assert!(long.var_fuel > short.var_fuel);

    // OutOfFuel traps before executing variable-length work
    let err = execute_std_binding_with_fuel(
        "std.json",
        "canonicalize",
        &[StdVal::Str(format!("{{\"k\":\"{}\"}}", "x".repeat(64)))],
        short.total(),
    )
    .expect_err("insufficient fuel must fail with OutOfFuel");
    assert!(matches!(err, StdError::OutOfFuel { .. }));
}

#[test]
fn test_std_math_deterministic_execution() {
    let (v, f) = execute_std_binding("std.math", "abs_int", &[StdVal::Int(-99)]).expect("abs");
    assert_eq!(v, StdVal::Int(99));
    assert_eq!(f.total(), 3);

    let (v, _) = execute_std_binding(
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
    assert_eq!(v, StdVal::Int(15));

    assert!(
        execute_std_binding(
            "std.math",
            "checked_add",
            &[
                StdVal::Int(15),
                StdVal::Int(10),
                StdVal::Int(0),
                StdVal::Int(20),
            ],
        )
        .is_err()
    );

    let (a, _) =
        execute_std_binding("std.math", "fixed_make", &[StdVal::Int(150), StdVal::Int(2)])
            .expect("fixed_make");
    let (b, _) =
        execute_std_binding("std.math", "fixed_make", &[StdVal::Int(200), StdVal::Int(2)])
            .expect("fixed_make");
    let (prod, _) = execute_std_binding(
        "std.math",
        "fixed_mul_round",
        &[a, b, StdVal::Str("HalfEven".to_string())],
    )
    .expect("fixed_mul_round");
    assert_eq!(prod, rec(&[("raw", StdVal::Int(300)), ("scale", StdVal::Int(2))]));
}

#[test]
fn test_std_decimal_pow10_table_and_rounding() {
    assert_eq!(POW10_I128[0], 1);
    assert_eq!(POW10_I128[18], 1_000_000_000_000_000_000);

    let (p6, _) =
        execute_std_binding("std.decimal", "_pow10", &[StdVal::Int(6)]).expect("_pow10");
    assert_eq!(p6, StdVal::Int(1_000_000));

    // Out-of-table exponent fails cleanly without panic
    assert!(execute_std_binding("std.decimal", "_pow10", &[StdVal::Int(99)]).is_err());

    let (rescaled, _) = execute_std_binding(
        "std.decimal",
        "rescale",
        &[StdVal::Int(125), StdVal::Int(2), StdVal::Int(4)],
    )
    .expect("rescale");
    assert_eq!(rescaled, StdVal::Int(12_500));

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
}

#[test]
fn test_std_float_canonical_nan_normalization_and_total_order() {
    let nan_variants: [u64; 4] = [
        0x7ff8_0000_0000_0000, // +qNaN
        0x7ff8_0000_0000_0001, // payloaded +qNaN
        0xfff8_1234_5678_9abc, // negative payloaded qNaN
        0x7ff0_0000_0000_0001, // signaling NaN
    ];
    for bits in nan_variants {
        assert_eq!(canonicalize_f64_bits(bits), CANONICAL_NAN_BITS);
        let (out, _) = execute_std_binding(
            "std.float",
            "canonicalize_bits",
            &[StdVal::Int(i128::from(bits))],
        )
        .expect("canonicalize_bits");
        assert_eq!(out, StdVal::Int(i128::from(CANONICAL_NAN_BITS)));
    }
    assert_eq!(canonicalize_f64_bits(NEG_ZERO_BITS), POS_ZERO_BITS);

    // 1.5 + 2.25 == 3.75
    let f1 = rec(&[("bits", StdVal::Int(i128::from(1.5_f64.to_bits())))]);
    let f2 = rec(&[("bits", StdVal::Int(i128::from(2.25_f64.to_bits())))]);
    let (sum, _) = execute_std_binding("std.float", "add", &[f1.clone(), f2.clone()]).expect("add");
    assert_eq!(
        sum,
        rec(&[("bits", StdVal::Int(i128::from(3.75_f64.to_bits())))])
    );

    // +inf + (-inf) produces canonical NaN
    let pos_inf = rec(&[("bits", StdVal::Int(i128::from(f64::INFINITY.to_bits())))]);
    let neg_inf = rec(&[("bits", StdVal::Int(i128::from(f64::NEG_INFINITY.to_bits())))]);
    let (nan_out, _) =
        execute_std_binding("std.float", "add", &[pos_inf.clone(), neg_inf]).expect("inf-inf");
    assert_eq!(
        nan_out,
        rec(&[("bits", StdVal::Int(i128::from(CANONICAL_NAN_BITS)))])
    );

    // require_finite rejects NaN and Inf
    assert!(
        execute_std_binding(
            "std.float",
            "require_finite",
            &[nan_out, StdVal::Str("QuietNaN".to_string())]
        )
        .is_err()
    );
    assert!(
        execute_std_binding(
            "std.float",
            "require_finite",
            &[f1, StdVal::Str("PosNormal".to_string())]
        )
        .is_ok()
    );
}

#[test]
fn test_std_text_bytes_collections_and_codec() {
    // std.text
    let (cont, _) =
        execute_std_binding("std.text", "is_utf8_continuation_byte", &[StdVal::Int(0xA0)])
            .expect("utf8 cont");
    assert_eq!(cont, StdVal::Bool(true));
    assert!(
        execute_std_binding(
            "std.text",
            "check_char_boundary",
            &[StdVal::Int(0x80), StdVal::Int(1), StdVal::Int(4)]
        )
        .is_err()
    );
    let (scanned, f_scan) = execute_std_binding(
        "std.text",
        "scan_prefix_limit",
        &[StdVal::Int(64), StdVal::Int(32), StdVal::Int(64)],
    )
    .expect("scan_prefix_limit");
    assert_eq!(scanned, StdVal::Int(32));
    assert_eq!(f_scan.var_fuel, 2);

    // std.bytes
    let (enc, _) = execute_std_binding(
        "std.bytes",
        "encode_u16",
        &[StdVal::Int(0x1234), StdVal::Str("BigEndian".to_string())],
    )
    .expect("encode_u16");
    assert_eq!(enc, rec(&[("b0", StdVal::Int(0x12)), ("b1", StdVal::Int(0x34))]));
    let (dec, _) = execute_std_binding(
        "std.bytes",
        "decode_u16",
        &[
            StdVal::Int(0x12),
            StdVal::Int(0x34),
            StdVal::Str("BigEndian".to_string()),
        ],
    )
    .expect("decode_u16");
    assert_eq!(dec, StdVal::Int(0x1234));

    // std.collections
    assert!(
        execute_std_binding(
            "std.collections",
            "require_deterministic_backing",
            &[StdVal::Bool(true)]
        )
        .is_err()
    );
    let (cnt, _) = execute_std_binding(
        "std.collections",
        "count_bounded_range",
        &[StdVal::Int(2), StdVal::Int(10), StdVal::Int(16)],
    )
    .expect("count_bounded_range");
    assert_eq!(cnt, StdVal::Int(8));

    // std.codec
    let (limits, _) =
        execute_std_binding("std.codec", "default_dos_limits", &[]).expect("dos limits");
    let manifest = rec(&[
        ("magic", StdVal::Str("GFCBOR1".to_string())),
        ("schema_version", StdVal::Int(1)),
        ("schema_hash_hex", StdVal::Str("deadbeef".to_string())),
        ("canonical_sorted_keys", StdVal::Bool(true)),
        ("strict_nfc", StdVal::Bool(true)),
    ]);
    assert!(execute_std_binding("std.codec", "validate_manifest", &[manifest]).is_ok());
    let frame = rec(&[
        ("byte_len", StdVal::Int(128)),
        ("nesting_depth", StdVal::Int(4)),
        ("item_count", StdVal::Int(16)),
        ("canonical", StdVal::Bool(true)),
    ]);
    assert!(
        execute_std_binding("std.codec", "check_frame_dos_bounds", &[frame, limits]).is_ok()
    );
}

#[test]
fn test_std_path_rejects_traversal_and_normalizes_relative_paths() {
    let (safe, _) = execute_std_binding(
        "std.path",
        "is_safe_segment",
        &[StdVal::Str("config.toml".to_string())],
    )
    .expect("safe segment");
    assert_eq!(safe, StdVal::Bool(true));

    let (unsafe_seg, _) = execute_std_binding(
        "std.path",
        "is_safe_segment",
        &[StdVal::Str("..".to_string())],
    )
    .expect("unsafe segment");
    assert_eq!(unsafe_seg, StdVal::Bool(false));

    let (norm, _) = execute_std_binding(
        "std.path",
        "normalize_path",
        &[StdVal::Str("a/./b/c.gift".to_string())],
    )
    .expect("normalize_path");
    assert_eq!(
        norm,
        rec(&[
            ("raw", StdVal::Str("a/b/c.gift".to_string())),
            ("depth", StdVal::Int(3)),
        ])
    );

    // Path traversal, absolute paths, and backslashes MUST be rejected
    assert!(
        execute_std_binding(
            "std.path",
            "normalize_path",
            &[StdVal::Str("a/../etc/passwd".to_string())]
        )
        .is_err()
    );
    assert!(
        execute_std_binding(
            "std.path",
            "normalize_path",
            &[StdVal::Str("/etc/passwd".to_string())]
        )
        .is_err()
    );
    assert!(
        execute_std_binding(
            "std.path",
            "join_path",
            &[
                StdVal::Str("safe/dir".to_string()),
                StdVal::Str("../escape".to_string()),
            ]
        )
        .is_err()
    );
}

#[test]
fn test_std_json_rfc8785_canonical_key_ordering() {
    let input = r#" { "b": 2, "a": { "z": true, "m": -0 }, "c": [1, 2] } "#;
    let (canon, fuel) = execute_std_binding(
        "std.json",
        "canonicalize",
        &[StdVal::Str(input.to_string())],
    )
    .expect("canonicalize");
    assert_eq!(
        canon,
        StdVal::Str(r#"{"a":{"m":0,"z":true},"b":2,"c":[1,2]}"#.to_string())
    );
    assert!(fuel.var_fuel >= 1);

    // RFC 8785 UTF-16 code unit ordering: U+1D11E (surrogate pair 0xD834 0xDD1E) < U+E000
    let utf16_json = "{\"\u{E000}\":1,\"\u{1D11E}\":2}";
    let (keys, _) = execute_std_binding(
        "std.json",
        "canonical_keys",
        &[StdVal::Str(utf16_json.to_string())],
    )
    .expect("canonical_keys");
    assert_eq!(keys, StdVal::Str("\u{1D11E},\u{E000}".to_string()));

    // Depth limit enforced
    assert!(
        execute_std_binding(
            "std.json",
            "canonicalize",
            &[StdVal::Str("[[[1]]]".to_string()), StdVal::Int(2)]
        )
        .is_err()
    );
}

#[test]
fn test_std_regex_bounded_linear_nfa_and_backref_rejection() {
    let (matched, _) = execute_std_binding(
        "std.regex",
        "is_match_bounded",
        &[
            StdVal::Str("^gift-[a-z]*$".to_string()),
            StdVal::Str("gift-a".to_string()),
        ],
    )
    .expect("regex match");
    assert_eq!(matched, StdVal::Bool(false));

    let (matched_ok, _) = execute_std_binding(
        "std.regex",
        "is_match_bounded",
        &[
            StdVal::Str("^gift-(vm|rust)+$".to_string()),
            StdVal::Str("gift-vmrust".to_string()),
        ],
    )
    .expect("regex alt");
    assert_eq!(matched_ok, StdVal::Bool(true));

    // Backreferences are rejected (zero-ReDoS)
    assert!(
        execute_std_binding(
            "std.regex",
            "is_match_bounded",
            &[
                StdVal::Str("(a)\\1".to_string()),
                StdVal::Str("aa".to_string()),
            ]
        )
        .is_err()
    );
}

#[test]
fn test_std_crypto_security_auth_cps_mem_observe_reconcile_saga_simd() {
    // std.crypto
    let domain = rec(&[
        ("prefix", StdVal::Str("gift.test".to_string())),
        ("version", StdVal::Int(1)),
    ]);
    let (d1, _) = execute_std_binding(
        "std.crypto",
        "hash_sha256_domain",
        &[domain.clone(), StdVal::Str("payload".to_string())],
    )
    .expect("sha256");
    let (d2, _) = execute_std_binding(
        "std.crypto",
        "hash_sha256_domain",
        &[domain.clone(), StdVal::Str("payload".to_string())],
    )
    .expect("sha256 repeat");
    assert_eq!(d1, d2);
    let (verified, _) =
        execute_std_binding("std.crypto", "verify_digest_ct", &[d1, d2]).expect("ct_eq");
    assert_eq!(verified, StdVal::Bool(true));
    let (b3, _) = execute_std_binding(
        "std.crypto",
        "hash_blake3_domain",
        &[domain, StdVal::Str("payload".to_string())],
    )
    .expect("blake3");
    assert!(matches!(b3, StdVal::Record(_)));

    // std.security
    let (joined_c, _) = execute_std_binding(
        "std.security",
        "join_conf",
        &[
            StdVal::Str("Public".to_string()),
            StdVal::Str("Secret".to_string()),
        ],
    )
    .expect("join_conf");
    assert_eq!(joined_c, StdVal::Str("Secret".to_string()));
    assert!(
        execute_std_binding(
            "std.security",
            "check_flow_non_interference",
            &[
                StdVal::Str("Secret".to_string()),
                StdVal::Str("Public".to_string()),
                StdVal::Str("Verified".to_string()),
                StdVal::Str("Verified".to_string()),
            ]
        )
        .is_err()
    );

    // std.auth
    assert!(
        execute_std_binding(
            "std.auth",
            "check_rbac",
            &[
                StdVal::Str("Auditor".to_string()),
                StdVal::Str("Write".to_string()),
            ]
        )
        .is_err()
    );
    let (rbac_ok, _) = execute_std_binding(
        "std.auth",
        "check_rbac",
        &[
            StdVal::Str("Admin".to_string()),
            StdVal::Str("Administer".to_string()),
        ],
    )
    .expect("rbac");
    assert_eq!(rbac_ok, StdVal::Bool(true));

    // std.cps
    let snap = rec(&[
        ("workflow_id", StdVal::Str("wf-1".to_string())),
        ("epoch", StdVal::Int(2)),
        ("schema_hash", StdVal::Str("abc123".to_string())),
    ]);
    let epoch = rec(&[
        ("generation", StdVal::Int(2)),
        ("schema_hash", StdVal::Str("abc123".to_string())),
    ]);
    assert_eq!(
        execute_std_binding("std.cps", "verify_snapshot_integrity", &[snap, epoch])
            .expect("cps")
            .0,
        StdVal::Bool(true)
    );

    // std.mem
    let (aligned, _) =
        execute_std_binding("std.mem", "align_up", &[StdVal::Int(13), StdVal::Int(8)])
            .expect("align_up");
    assert_eq!(aligned, StdVal::Int(16));

    // std.observe
    let secret_log = rec(&[
        ("trace_id", StdVal::Str("t-1".to_string())),
        ("max_conf", StdVal::Str("Secret".to_string())),
    ]);
    assert!(execute_std_binding("std.observe", "check_log_redaction", &[secret_log]).is_err());

    // std.reconcile
    let tri = rec(&[
        ("batch_id", StdVal::Str("b-1".to_string())),
        ("internal_minor", StdVal::Int(1000)),
        ("rail_minor", StdVal::Int(1000)),
        ("bank_minor", StdVal::Int(1005)),
    ]);
    let thresh = rec(&[("halt_drift_minor", StdVal::Int(10))]);
    let (report, _) =
        execute_std_binding("std.reconcile", "classify_tri_snapshot", &[tri, thresh])
            .expect("reconcile");
    assert_eq!(
        report,
        rec(&[
            ("batch_id", StdVal::Str("b-1".to_string())),
            ("state", StdVal::Str("DriftWarning".to_string())),
            ("verdict", StdVal::Str("CanaryAlert".to_string())),
            ("max_drift_minor", StdVal::Int(5)),
        ])
    );

    // std.saga
    let (bjoin, _) = execute_std_binding(
        "std.saga",
        "belnap_join",
        &[
            StdVal::Str("TrueOnly".to_string()),
            StdVal::Str("FalseOnly".to_string()),
        ],
    )
    .expect("belnap_join");
    assert_eq!(bjoin, StdVal::Str("BothConflict".to_string()));
    let voucher = rec(&[("state", StdVal::Str("UnknownDisconnect".to_string()))]);
    let (act, _) =
        execute_std_binding("std.saga", "evaluate_ctd_action", &[voucher]).expect("ctd");
    assert_eq!(act, StdVal::Str("HoldForReconcile".to_string()));

    // std.simd
    let (v1, _) =
        execute_std_binding("std.simd", "splat_i64x4", &[StdVal::Int(3)]).expect("splat4");
    let (v2, _) =
        execute_std_binding("std.simd", "splat_i64x4", &[StdVal::Int(4)]).expect("splat4");
    let (vsum, _) = execute_std_binding("std.simd", "add_i64x4", &[v1, v2]).expect("add4");
    let (red, _) =
        execute_std_binding("std.simd", "reduce_sum_i64x4", &[vsum]).expect("reduce4");
    assert_eq!(red, StdVal::Int(28));
}

#[test]
fn host_capabilities_and_unknown_intrinsics_fail_closed() {
    let host_err = execute_std_binding("std.cps", "persist_verified_cps", &[])
        .expect_err("host-port op must fail closed");
    assert!(matches!(host_err, StdError::HostCapabilityDenied { .. }));
    assert!(host_err
        .to_string()
        .starts_with(ERR_E_VM_STD_HOST_CAPABILITY_DENIED));

    let unimpl_err = execute_std_binding("std.codec", "canonical_hash_stub", &[StdVal::Int(42)])
        .expect_err("unimplemented intrinsic must fail closed");
    assert!(matches!(unimpl_err, StdError::Unimplemented { .. }));
    assert!(unimpl_err
        .to_string()
        .starts_with(ERR_E_VM_STD_UNIMPLEMENTED));
}
