// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn catalog_contains_all_42_std_modules() {
    let catalog = std_module_catalog();
    assert_eq!(CANONICAL_STD_MODULES.len(), 35);
    assert_eq!(HELPER_STD_MODULES.len(), 4);
    assert_eq!(CORE_KERNEL_STD_MODULES.len(), 3);
    assert_eq!(catalog.len(), 42);

    for module in CANONICAL_STD_MODULES {
        assert!(
            catalog.contains(module),
            "missing canonical module: {module}"
        );
    }
    assert!(catalog.contains("std.ffi"));
    assert!(catalog.contains("std.test"));
    assert!(catalog.contains("std.console"));
    assert!(catalog.contains("std.fs"));
    assert!(catalog.contains("std.core"));
    assert!(catalog.contains("std.security"));
    assert!(catalog.contains("std.float"));
}

#[test]
fn std_core_and_std_security_resolve_in_catalog_and_registry() {
    let catalog = std_module_catalog();
    assert!(
        catalog.contains("std.core"),
        "std.core must be in std_module_catalog() to avoid E-MOD-UNKNOWN-STD"
    );
    assert!(
        catalog.contains("std.security"),
        "std.security must be in std_module_catalog() to avoid E-MOD-UNKNOWN-STD"
    );

    let core_fns = module_functions("std.core");
    assert!(
        !core_fns.is_empty(),
        "std.core must expose registered signatures"
    );
    let clamp_int = lookup_std_fn("std.core", "clamp_int").expect("std.core::clamp_int");
    assert_eq!(clamp_int.required_effect, "Pure");
    assert!(!clamp_int.returns_untrusted);

    let sec_fns = module_functions("std.security");
    assert!(
        !sec_fns.is_empty(),
        "std.security must expose registered signatures"
    );
    let wrap_untrusted =
        lookup_std_fn("std.security", "wrap_untrusted").expect("std.security::wrap_untrusted");
    assert_eq!(wrap_untrusted.required_effect, "Pure");
    assert!(wrap_untrusted.returns_untrusted);

    let flow_check = lookup_std_fn("std.security", "check_flow_non_interference")
        .expect("std.security::check_flow_non_interference");
    assert_eq!(flow_check.required_effect, "Pure");
    assert!(!flow_check.returns_untrusted);

    assert_eq!(
        classify_std_module_tier("std.core"),
        Eb3StdTier::V01VerticalSpine
    );
    assert_eq!(
        classify_std_module_tier("std.security"),
        Eb3StdTier::V05ProductionCore
    );
}

#[test]
fn every_catalog_module_has_registered_signatures() {
    let catalog = std_module_catalog();
    let registry = std_fn_registry();

    // Ensure no duplicate (module, name) entries exist in STD_FN_SIGNATURES.
    assert_eq!(registry.len(), STD_FN_SIGNATURES.len());

    for module in &catalog {
        let fns = module_functions(module);
        assert!(
            !fns.is_empty(),
            "catalog module {module} has no registered StdFnSig entries"
        );
    }

    // Ensure every registered signature belongs to a module in the catalog.
    for ((module, _), sig) in &registry {
        assert!(
            catalog.contains(module),
            "signature {}::{} references unknown module {module}",
            sig.module,
            sig.name
        );
    }
}

#[test]
fn layer2_core_contracts_are_enforced() {
    let ai_adjudicate =
        lookup_std_fn("std.ai", "request_and_adjudicate").expect("std.ai::request_and_adjudicate");
    assert_eq!(
        ai_adjudicate.required_effect,
        "ModelGateway, HitlReviewQueue"
    );
    assert!(!ai_adjudicate.returns_untrusted);
    assert!(ai_adjudicate.params.contains("model_id: Text"));
    assert_eq!(ai_adjudicate.return_ty, "Outcome<GateVerdict, AiError>");

    let ffi_inspect = lookup_std_fn("std.ffi", "inspect_panic_boundary")
        .expect("std.ffi::inspect_panic_boundary");
    assert_eq!(ffi_inspect.required_effect, "Pure");
    assert!(ffi_inspect.returns_untrusted);
    assert_eq!(
        ffi_inspect.return_ty,
        "Outcome<Untrusted<RawHostOutput>, FfiError>"
    );

    let ffi_call =
        lookup_std_fn("std.ffi", "call_zone_c_adapter").expect("std.ffi::call_zone_c_adapter");
    assert_eq!(ffi_call.required_effect, "ZoneCHost");
    assert!(!ffi_call.returns_untrusted);

    let db_commit = lookup_std_fn("std.db", "commit_serializable_idempotent")
        .expect("std.db::commit_serializable_idempotent");
    assert_eq!(db_commit.required_effect, "Db");
    assert!(!db_commit.returns_untrusted);
    assert_eq!(db_commit.return_ty, "Outcome<CommitReceipt, DbError>");

    let codec_decode = lookup_std_fn("std.codec", "decode_verified_gfcbor1")
        .expect("std.codec::decode_verified_gfcbor1");
    assert_eq!(codec_decode.required_effect, "CanonicalCodec");
    assert!(!codec_decode.returns_untrusted);

    let http_send = lookup_std_fn("std.http", "send_idempotent_request")
        .expect("std.http::send_idempotent_request");
    assert_eq!(http_send.required_effect, "HttpTransport");
    assert!(!http_send.returns_untrusted);

    let net_fetch =
        lookup_std_fn("std.net", "http_fetch_untrusted").expect("std.net::http_fetch_untrusted");
    assert_eq!(net_fetch.required_effect, "HttpClient");
    assert!(net_fetch.returns_untrusted);

    let time_lease =
        lookup_std_fn("std.time", "acquire_lease_window").expect("std.time::acquire_lease_window");
    assert_eq!(time_lease.required_effect, "MonotonicClock");
    assert!(!time_lease.returns_untrusted);

    assert!(lookup_std_fn("std.unknown", "missing").is_none());
    assert!(lookup_std_fn("std.db", "nonexistent").is_none());
}

#[test]
fn prelude_excludes_ambient_authority_effects() {
    assert!(is_prelude_symbol("Int"));
    assert!(is_prelude_symbol("Text"));
    assert!(is_prelude_symbol("Untrusted"));
    assert!(is_prelude_symbol("ScaledI64"));

    assert!(!is_prelude_symbol("Db"));
    assert!(!is_prelude_symbol("Http"));
    assert!(!is_prelude_symbol("Ai"));
    assert!(!is_prelude_symbol("Ffi"));
    assert!(!is_prelude_symbol("Clock"));
}

#[test]
fn core_p1_prelude_symbols_are_complete_unique_and_pure() {
    let symbols = core_p1_prelude_symbols();
    assert_eq!(CORE_P1_PRELUDE_SYMBOLS.len(), 13);
    assert_eq!(symbols.len(), CORE_P1_PRELUDE_SYMBOLS.len());

    for expected in [
        "Untrusted",
        "Outcome",
        "Outcome4",
        "Option",
        "Result",
        "Decimal",
        "HalfEven",
        "TotalF64",
        "Text",
        "Bytes",
        "Unit",
        "Console",
        "Fs",
    ] {
        assert!(
            is_core_prelude_symbol(expected),
            "missing core P1 prelude symbol: {expected}"
        );
        assert!(symbols.contains(expected));
    }

    let owned = String::from("Decimal");
    assert!(is_core_prelude_symbol(&owned));

    for rejected in ["Db", "Http", "Ai", "Ffi", "Clock", "decimal", "HashMap", ""] {
        assert!(
            !is_core_prelude_symbol(rejected),
            "unexpected core P1 prelude symbol accepted: {rejected}"
        );
    }
}

#[test]
fn deterministic_iter_combinators_cover_zero_keyword_methods() {
    let combinators = deterministic_iter_combinators();
    assert_eq!(DETERMINISTIC_ITER_COMBINATORS.len(), 7);
    assert_eq!(combinators.len(), DETERMINISTIC_ITER_COMBINATORS.len());

    for expected in ["rev", "step", "indexed", "take", "filter", "map", "fold"] {
        assert!(
            is_deterministic_iter_combinator(expected),
            "missing deterministic iter combinator: {expected}"
        );
        assert!(combinators.contains(expected));
    }

    let owned = String::from("indexed");
    assert!(is_deterministic_iter_combinator(&owned));

    for rejected in [
        "while",
        "loop",
        "par_iter",
        "unbounded",
        "for_each",
        "REV",
        ".rev",
        "",
    ] {
        assert!(
            !is_deterministic_iter_combinator(rejected),
            "unexpected iter combinator accepted: {rejected}"
        );
    }
}

#[test]
fn eb3_std_tier_classification_partitions_catalog() {
    assert_eq!(
        classify_std_module_tier("std.collections"),
        Eb3StdTier::V01VerticalSpine
    );
    assert_eq!(
        classify_std_module_tier("std.decimal"),
        Eb3StdTier::V01VerticalSpine
    );
    assert_eq!(
        classify_std_module_tier("std.db"),
        Eb3StdTier::V05ProductionCore
    );
    assert_eq!(
        classify_std_module_tier("std.ffi"),
        Eb3StdTier::V05ProductionCore
    );
    assert_eq!(
        classify_std_module_tier("std.ai"),
        Eb3StdTier::V10FullEcosystem
    );
    assert_eq!(
        classify_std_module_tier("std.ui"),
        Eb3StdTier::V10FullEcosystem
    );

    let catalog = std_module_catalog();
    let mut v01 = 0usize;
    let mut v05 = 0usize;
    let mut v10 = 0usize;
    for module in &catalog {
        match classify_std_module_tier(module) {
            Eb3StdTier::V01VerticalSpine => v01 += 1,
            Eb3StdTier::V05ProductionCore => v05 += 1,
            Eb3StdTier::V10FullEcosystem => v10 += 1,
        }
    }
    assert!(v01 > 0 && v05 > 0 && v10 > 0);
    assert_eq!(v01 + v05 + v10, catalog.len());
}

#[test]
fn embedded_std_source_loads_all_42_catalog_modules_non_empty() {
    let catalog = std_module_catalog();
    assert_eq!(catalog.len(), 42);
    for module in &catalog {
        let source = embedded_std_source(module)
            .unwrap_or_else(|| panic!("missing embedded std source for {module}"));
        assert!(
            !source.trim().is_empty(),
            "embedded std source for {module} must be non-empty"
        );
    }
    assert!(embedded_std_source("std.nonexistent").is_none());
    assert!(embedded_std_source("core").is_none());
    assert!(embedded_std_source("").is_none());
}

#[test]
fn extract_std_exports_resolves_std_core_symbols() {
    let exports = extract_std_exports("std.core").expect("std.core exports");
    assert_eq!(exports.module, "std.core");
    assert!(exports.ports.is_empty());
    assert!(exports.units.is_empty());

    for expected_type in [
        "Ordering",
        "Option",
        "Result",
        "Outcome",
        "CoreError",
        "BoundedSlice",
        "BoundedCursor",
    ] {
        assert!(
            exports.types.iter().any(|name| name == expected_type),
            "missing std.core type: {expected_type}"
        );
    }

    for expected_fn in [
        "compare_int",
        "is_some",
        "option_unwrap_or",
        "is_ok",
        "result_unwrap_or",
        "outcome_rank",
        "join_outcome_rank",
        "clamp_int",
        "check_index",
    ] {
        assert!(
            exports.fns.iter().any(|name| name == expected_fn),
            "missing std.core fn: {expected_fn}"
        );
    }

    // Methods inside `type BoundedSlice` must not leak as top-level module functions.
    assert!(!exports.fns.iter().any(|name| name == "is_empty"));
    assert!(!exports.fns.iter().any(|name| name == "remaining_capacity"));
}

#[test]
fn extract_std_exports_resolves_std_security_symbols() {
    let exports = extract_std_exports("std.security").expect("std.security exports");
    assert_eq!(exports.module, "std.security");

    for expected_type in [
        "ConfLevel",
        "IntegLevel",
        "SecurityError",
        "Qual",
        "Secret",
        "Untrusted",
        "Verified",
        "Principal",
        "AuthzProof",
        "InformationFlowGuard",
    ] {
        assert!(
            exports.types.iter().any(|name| name == expected_type),
            "missing std.security type: {expected_type}"
        );
    }

    for expected_fn in [
        "conf_rank",
        "integ_rank",
        "join_conf",
        "join_integ",
        "check_flow_non_interference",
        "wrap_secret",
        "wrap_untrusted",
        "endorse_verified",
        "validate_principal_clearance",
        "validate_authz_proof",
    ] {
        assert!(
            exports.fns.iter().any(|name| name == expected_fn),
            "missing std.security fn: {expected_fn}"
        );
    }
}

#[test]
fn extract_std_exports_resolves_ports_and_units() {
    let db = extract_std_exports("std.db").expect("std.db exports");
    assert!(db.ports.iter().any(|name| name == "Db"));
    assert!(db.types.iter().any(|name| name == "TenantContext"));
    assert!(
        db.fns
            .iter()
            .any(|name| name == "commit_serializable_idempotent")
    );

    let http = extract_std_exports("std.http").expect("std.http exports");
    assert!(http.ports.iter().any(|name| name == "HttpTransport"));
    assert!(http.types.iter().any(|name| name == "HttpRequest"));
    assert!(
        http.fns
            .iter()
            .any(|name| name == "send_idempotent_request")
    );

    let units = extract_std_exports("std.units").expect("std.units exports");
    for expected_unit in [
        "Meter",
        "Second",
        "Millis",
        "BasisPoints",
        "Cents",
        "Speed",
        "MillisRate",
    ] {
        assert!(
            units.units.iter().any(|name| name == expected_unit),
            "missing std.units unit: {expected_unit}"
        );
    }
}

#[test]
fn extract_std_exports_is_deterministic_across_all_42_modules() {
    let catalog = std_module_catalog();
    assert_eq!(catalog.len(), 42);
    for module in &catalog {
        let first = extract_std_exports(module)
            .unwrap_or_else(|| panic!("failed to extract exports for {module}"));
        let second = extract_std_exports(module)
            .unwrap_or_else(|| panic!("failed second extraction for {module}"));
        assert_eq!(first, second, "non-deterministic extraction for {module}");
        let total = first.types.len() + first.fns.len() + first.ports.len() + first.units.len();
        assert!(
            total > 0,
            "module {module} must export at least one real symbol"
        );
    }
    assert!(extract_std_exports("std.unknown").is_none());
}

#[test]
fn all_std_fn_signatures_exist_verbatim_in_embedded_std_sources() {
    let catalog = std_module_catalog();
    assert_eq!(catalog.len(), 42);

    let mut registered_by_module: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();

    for sig in STD_FN_SIGNATURES {
        let source = embedded_std_source(sig.module).unwrap_or_else(|| {
            panic!(
                "missing embedded source for signature {}::{}",
                sig.module, sig.name
            )
        });
        let exports = extract_std_exports(sig.module).unwrap_or_else(|| {
            panic!(
                "failed to extract exports for signature {}::{}",
                sig.module, sig.name
            )
        });
        assert!(
            exports.fns.iter().any(|name| name == sig.name),
            "ghost API detected: {}::{} is not a top-level fn in {}.gift",
            sig.module,
            sig.name,
            sig.module
        );
        let fn_decl_prefix = format!("fn {}", sig.name);
        assert!(
            source.contains(&fn_decl_prefix),
            "embedded source for {} missing `{}` declaration",
            sig.module,
            fn_decl_prefix
        );
        assert!(
            !sig.return_ty.trim().is_empty(),
            "signature {}::{} must record a non-empty return_ty",
            sig.module,
            sig.name
        );
        registered_by_module
            .entry(sig.module)
            .or_default()
            .insert(sig.name);
    }

    // Reverse completeness check: every top-level `fn` in every `std/*.gift` file
    // is registered in `STD_FN_SIGNATURES` (exact 1:1 bijection).
    for module in &catalog {
        let exports =
            extract_std_exports(module).unwrap_or_else(|| panic!("missing exports for {module}"));
        let registered = registered_by_module
            .get(module)
            .unwrap_or_else(|| panic!("no registered signatures for {module}"));
        for fn_name in &exports.fns {
            assert!(
                registered.contains(fn_name.as_str()),
                "top-level fn {}::{} in std/*.gift is missing from STD_FN_SIGNATURES",
                module,
                fn_name
            );
        }
        assert_eq!(
            registered.len(),
            exports.fns.len(),
            "signature count mismatch for {module}"
        );
    }
}

#[test]
fn wave21_new_std_modules_are_resolvable_in_catalog_registry_and_exports() {
    let catalog = std_module_catalog();
    for module in [
        "std.path",
        "std.regex",
        "std.process",
        "std.rand",
        "std.json",
    ] {
        assert!(catalog.contains(module), "missing Wave 21 module: {module}");
        assert!(
            embedded_std_source(module).is_some(),
            "missing embedded source for {module}"
        );
        let exports = extract_std_exports(module).expect("wave 21 exports");
        assert!(!exports.fns.is_empty(), "{module} must export functions");
        assert!(
            !module_functions(module).is_empty(),
            "{module} must have signatures"
        );
    }

    assert!(lookup_std_fn("std.path", "normalize_depth").is_some());
    assert!(lookup_std_fn("std.regex", "validate_state_budget").is_some());
    let proc_run =
        lookup_std_fn("std.process", "process_run_argv").expect("std.process::process_run_argv");
    assert_eq!(proc_run.required_effect, "Process");
    let ent = lookup_std_fn("std.rand", "entropy_u64").expect("std.rand::entropy_u64");
    assert_eq!(ent.required_effect, "Entropy");
    assert!(lookup_std_fn("std.json", "validate_json_depth").is_some());

    assert!(is_prelude_symbol("Process"));
    assert!(is_prelude_symbol("Entropy"));
    assert!(is_prelude_symbol("JsonKind"));
}

#[test]
fn wave28_all_42_disk_std_modules_and_wave20_21_signatures_and_tiers_verified() {
    let std_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let entries = std::fs::read_dir(&std_dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", std_dir.display()));

    let mut disk_modules: BTreeSet<String> = BTreeSet::new();
    for entry in entries {
        let entry = entry.unwrap_or_else(|err| panic!("failed to read std dir entry: {err}"));
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("gift")
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            disk_modules.insert(format!("std.{stem}"));
        }
    }

    assert_eq!(
        disk_modules.len(),
        42,
        "expected exactly 42 on-disk std/*.gift modules, found {}",
        disk_modules.len()
    );
    assert_eq!(CANONICAL_STD_MODULES.len(), 35);

    let catalog = std_module_catalog();
    assert_eq!(catalog.len(), disk_modules.len());

    for module in &disk_modules {
        assert!(
            catalog.contains(module.as_str()),
            "on-disk module `{module}` is missing from std_module_catalog()"
        );
        assert!(
            embedded_std_source(module).is_some_and(|src| !src.trim().is_empty()),
            "on-disk module `{module}` must have non-empty embedded source"
        );
        let fns = module_functions(module);
        assert!(
            !fns.is_empty(),
            "on-disk module `{module}` must register at least one function signature"
        );
        for sig in fns {
            assert!(!sig.name.trim().is_empty(), "{module} has empty fn name");
            assert!(
                !sig.return_ty.trim().is_empty(),
                "{module}::{} has empty return type",
                sig.name
            );
            assert!(
                !sig.required_effect.trim().is_empty(),
                "{module}::{} has empty required_effect",
                sig.name
            );
        }
    }

    // Verify all 8 Wave 20-21 modules: exact tier, non-empty signatures, and pure/port effect classification.
    let wave20_21_specs: [(&str, Eb3StdTier, Option<&str>); 8] = [
        (
            "std.console",
            Eb3StdTier::V05ProductionCore,
            Some("Console"),
        ),
        ("std.fs", Eb3StdTier::V05ProductionCore, Some("Fs")),
        ("std.float", Eb3StdTier::V01VerticalSpine, None),
        ("std.path", Eb3StdTier::V01VerticalSpine, None),
        ("std.regex", Eb3StdTier::V01VerticalSpine, None),
        (
            "std.process",
            Eb3StdTier::V05ProductionCore,
            Some("Process"),
        ),
        ("std.rand", Eb3StdTier::V05ProductionCore, Some("Entropy")),
        ("std.json", Eb3StdTier::V01VerticalSpine, None),
    ];

    for (module, expected_tier, required_port_effect) in wave20_21_specs {
        assert_eq!(
            classify_std_module_tier(module),
            expected_tier,
            "unexpected EB-3 tier classification for `{module}`"
        );
        let fns = module_functions(module);
        assert!(
            !fns.is_empty(),
            "Wave 20-21 module `{module}` must have non-empty function signatures"
        );
        match required_port_effect {
            None => {
                assert!(
                    fns.iter().all(|sig| sig.required_effect == "Pure"),
                    "pure Wave 20-21 module `{module}` must only declare Pure functions"
                );
            }
            Some(effect_name) => {
                assert!(
                    fns.iter().any(|sig| sig.required_effect == effect_name),
                    "port Wave 20-21 module `{module}` must declare at least one `{effect_name}` effect function"
                );
            }
        }
    }
}
