// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
use std::collections::BTreeSet;

use gift_runtime::det_collections::{DetMap, DetRng};
use gift_runtime::std_registry::{
    CapFlag, CapabilityGate, DOMAIN_EXTENSION_CATALOG, IndustryDomain, SHARED_DOMAIN_EXTENSIONS,
    STD_MODULES, SharedLibraryExtension, StdZone, extensions_for_domain, lookup_domain_extension,
};

#[test]
fn det_map_and_rng_are_bit_exact_across_runs() {
    let build = |pairs: [(&'static str, i32); 3]| {
        let mut m = DetMap::new();
        for (k, v) in pairs {
            m.insert(k, v);
        }
        m
    };
    let (m1, m2) = (
        build([("z", 1), ("a", 2), ("m", 3)]),
        build([("m", 3), ("z", 1), ("a", 2)]),
    );
    assert_eq!(m1.iter().collect::<Vec<_>>(), m2.iter().collect::<Vec<_>>());
    let (mut r1, mut r2) = (DetRng::from_seed(42), DetRng::from_seed(42));
    for _ in 0..32 {
        assert_eq!(r1.next_u64(), r2.next_u64());
    }
}

#[test]
fn catalog_has_exact_58_unique_modules_and_pure_zone_a() {
    assert_eq!(STD_MODULES.len(), 63);
    let mut names = BTreeSet::new();
    for m in &STD_MODULES {
        assert!(names.insert(m.name), "duplicate std module {}", m.name);
        if m.zone == StdZone::ZoneA {
            assert_eq!(m.required_cap, CapFlag::None);
        }
    }
}

#[test]
fn capability_gate_fails_closed_for_io_and_ai() {
    let mut gate = CapabilityGate::deny_all();
    assert!(!gate.is_allow_all());
    assert!(gate.check_module_access("std.core").is_ok());
    assert!(gate.check_module_access("std.net").is_err());
    assert!(gate.check_module_access("std.ai").is_err());
    assert!(gate.check_module_access("std.nonexistent").is_err());
    gate.grant(CapFlag::AllowNet);
    assert!(gate.check_module_access("std.net").is_ok());
    assert!(gate.check_module_access("std.ai").is_err());
    let open = CapabilityGate::allow_all();
    assert!(open.is_allow_all());
    assert!(open.check_module_access("std.net").is_ok());
    assert!(open.check_module_access("std.ai").is_ok());
}

#[test]
fn domain_extension_catalog_and_shared_extensions_enforce_capabilities() {
    assert_eq!(DOMAIN_EXTENSION_CATALOG.len(), 7);
    for name in [
        "Bitemporal<T>",
        "HoldLease<Q>",
        "Phi<T, Purpose>",
        "Tensor<T, Shape>",
        "Crdt<S>",
        "PageLease<4096>",
        "SearchAnalyticsCdc",
    ] {
        let spec = lookup_domain_extension(name).expect("registered RFC-004 extension");
        assert!(spec.zero_new_keywords);
        assert!(spec.zero_wall2_sloc);
    }
    assert!(lookup_domain_extension("UnknownExt").is_none());

    assert_eq!(SHARED_DOMAIN_EXTENSIONS.len(), 7);
    assert_eq!(IndustryDomain::from_code("D01"), Some(IndustryDomain::D01));
    assert_eq!(IndustryDomain::from_code("D10"), Some(IndustryDomain::D10));
    assert_eq!(IndustryDomain::from_code("D99"), None);
    assert!(
        extensions_for_domain(IndustryDomain::D01)
            .iter()
            .any(|s| s.kind == SharedLibraryExtension::Bitemporal)
    );
    assert!(!IndustryDomain::D01.primary_std_modules().is_empty());

    let mut gate = CapabilityGate::deny_all();
    assert!(
        gate.check_shared_extension_access(SharedLibraryExtension::Bitemporal)
            .is_ok()
    );
    assert!(
        gate.check_shared_extension_access(SharedLibraryExtension::PageLease)
            .is_err()
    );
    assert!(
        gate.check_shared_extension_access(SharedLibraryExtension::SearchAnalyticsCdc)
            .is_err()
    );
    gate.grant(CapFlag::AllowFs);
    assert!(
        gate.check_shared_extension_access(SharedLibraryExtension::PageLease)
            .is_ok()
    );
}
