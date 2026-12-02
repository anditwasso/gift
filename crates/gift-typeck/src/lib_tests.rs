// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `lib`.

use super::*;

#[test]
fn zone_ordering_and_join() {
    assert!(Zone::ZoneA <= Zone::ZoneB && Zone::ZoneB <= Zone::ZoneC && Zone::ZoneA < Zone::ZoneC);
    assert_eq!(Zone::ZoneA.join(Zone::ZoneB), Zone::ZoneB);
    assert_eq!(Zone::ZoneB.join(Zone::ZoneC), Zone::ZoneC);
    assert_eq!(Zone::ZoneC.join(Zone::ZoneA), Zone::ZoneC);
    assert_eq!(Zone::ZoneA.join(Zone::ZoneA), Zone::ZoneA);
}

#[test]
fn vis_lattice_and_leak_check() {
    assert!(Vis::Priv < Vis::Pkg && Vis::Pkg < Vis::Workspace && Vis::Workspace < Vis::Pub);
    assert_eq!(Vis::default_for_ident("_secret_fn"), Vis::Priv);
    assert_eq!(Vis::default_for_ident("public_in_pkg"), Vis::Pkg);

    for (vis, rel, ok) in [
        (Vis::Priv, AccessRelation::SameFile, true),
        (Vis::Priv, AccessRelation::WhiteBoxTestPair, true),
        (Vis::Priv, AccessRelation::SamePackage, false),
        (Vis::Pkg, AccessRelation::SameWorkspace, false),
        (Vis::Workspace, AccessRelation::SameWorkspace, true),
        (Vis::Workspace, AccessRelation::ExternalPackage, false),
        (Vis::Pub, AccessRelation::ExternalPackage, true),
    ] {
        assert_eq!(vis.can_access(rel), ok);
    }

    assert_eq!(
        Vis::Pub.check_signature_visibility(&[Vis::Pub, Vis::Pkg]),
        Err(E_VIS_LEAK)
    );
    assert_eq!(
        Vis::Pkg.check_signature_visibility(&[Vis::Pub, Vis::Workspace, Vis::Pkg]),
        Ok(())
    );
}

#[test]
fn capvec5_invariants_and_secret_pure_frozen_forbid() {
    assert_eq!(
        CapVec5::checked(true, false, true, true, false),
        Err(E_CAP_PERSISTED_INVARIANT)
    );
    assert_eq!(
        CapVec5::checked(true, true, false, true, false),
        Err(E_CAP_PERSISTED_INVARIANT)
    );
    assert!(CapVec5::checked(true, true, true, true, true).is_ok());

    let plain = CapVec5::derive(
        TypeProps {
            is_send: true,
            ..TypeProps::default()
        },
        true,
    );
    assert_eq!(plain, CapVec5::TOP);
    assert!(plain.satisfies_persisted_invariant());

    let secret = CapVec5::derive(
        TypeProps {
            is_send: true,
            is_secret: true,
            has_finalizer: true,
            ..TypeProps::default()
        },
        true,
    );
    assert!(
        !secret.can_copy
            && secret.can_send
            && !secret.can_codec
            && !secret.can_persisted
            && !secret.is_pure_frozen
    );
    assert!(secret.satisfies_persisted_invariant());

    let secret_without_flag = CapVec5::derive(
        TypeProps {
            is_send: true,
            is_secret: true,
            ..TypeProps::default()
        },
        true,
    );
    assert!(!secret_without_flag.is_pure_frozen);

    let interior_mut = CapVec5::derive(
        TypeProps {
            is_send: true,
            has_interior_mut: true,
            ..TypeProps::default()
        },
        false,
    );
    assert!(!interior_mut.can_persisted && !interior_mut.is_pure_frozen);

    let combined = plain.meet(secret);
    assert!(combined.le(plain) && combined.le(secret) && !combined.is_pure_frozen);
}

#[test]
fn unit_tag_si_algebra_and_currency_isolation() {
    let meter = DimVec {
        m: 1,
        ..DimVec::ZERO
    };
    let second = DimVec {
        s: 1,
        ..DimVec::ZERO
    };
    assert_eq!(meter.div(second).mul(second), meter);

    let (usd, eur) = (UnitTag::currency("USD"), UnitTag::currency("EUR"));
    assert_ne!(usd, eur);
    assert!(!usd.add_compatible(&eur));
    assert!(usd.add_compatible(&UnitTag::currency("USD")));
    assert!(!UnitTag::si(meter).add_compatible(&UnitTag::si(second)));
}
