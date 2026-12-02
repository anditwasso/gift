// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `lattice`.

use super::*;

#[test]
fn lattice_laws_exhaustive_b5() {
    let masks: Vec<CapMask> = (0u8..=31).map(CapMask::from_bits_truncate).collect();
    for &a in &masks {
        assert_eq!(CapLattice::meet(a, a), a);
        assert_eq!(CapLattice::join(a, a), a);
        assert_eq!(CapLattice::meet(a, CapMask::TOP), a);
        assert_eq!(CapLattice::meet(a, CapMask::BOT), CapMask::BOT);
        assert_eq!(CapLattice::join(a, CapMask::BOT), a);
        assert_eq!(CapLattice::join(a, CapMask::TOP), CapMask::TOP);

        for &b in &masks {
            assert_eq!(CapLattice::meet(a, b), CapLattice::meet(b, a));
            assert_eq!(CapLattice::join(a, b), CapLattice::join(b, a));
            assert_eq!(CapLattice::meet(a, CapLattice::join(a, b)), a);
            assert_eq!(CapLattice::join(a, CapLattice::meet(a, b)), a);
            assert_eq!(CapLattice::satisfies(a, b), CapLattice::meet(a, b) == b);

            for &c in &masks {
                assert_eq!(
                    CapLattice::meet(CapLattice::meet(a, b), c),
                    CapLattice::meet(a, CapLattice::meet(b, c))
                );
                assert_eq!(
                    CapLattice::join(CapLattice::join(a, b), c),
                    CapLattice::join(a, CapLattice::join(b, c))
                );
            }
        }
    }
}

#[test]
fn persisted_implication_law_and_diagnostics() {
    let bad_no_send = CapMask::COPY | CapMask::CODEC | CapMask::PERSISTED;
    assert!(!bad_no_send.persisted_invariant_holds());
    assert_eq!(
        CapLattice::validate_mask("LocalHandle", bad_no_send)
            .unwrap_err()
            .code,
        E_CAP_PERSISTED_INVARIANT
    );
    assert!(!bad_no_send.normalize().is_persisted());
    assert!(bad_no_send.normalize().persisted_invariant_holds());

    let bad_no_codec = CapMask::COPY | CapMask::SEND | CapMask::PERSISTED;
    assert!(!bad_no_codec.persisted_invariant_holds());
    assert!(!bad_no_codec.normalize().is_persisted());

    let good = CapMask::SEND | CapMask::CODEC | CapMask::PERSISTED;
    assert!(good.persisted_invariant_holds());
    assert_eq!(CapLattice::validate_mask("Snapshot", good), Ok(good));

    for (name, actual, req, expected) in [
        (
            "PtrInt",
            CapMask::COPY | CapMask::SEND,
            CapMask::PERSISTED,
            E_CAP_NOT_PERSISTED,
        ),
        ("ArenaRef", CapMask::COPY, CapMask::SEND, E_CAP_NOT_SEND),
        (
            "PtrInt",
            CapMask::COPY | CapMask::SEND,
            CapMask::CODEC,
            E_CAP_NO_CODEC,
        ),
        (
            "MutexInt",
            CapMask::SEND | CapMask::CODEC,
            CapMask::PURE_FROZEN,
            E_MEM_PUREFROZEN_VIOLATION,
        ),
    ] {
        assert_eq!(
            CapLattice::check_satisfies(name, actual, req)
                .unwrap_err()
                .code,
            expected
        );
    }
}

#[test]
fn pure_frozen_propagation_across_generic_params() {
    let t_pure = CapMask::ALL;
    let u_interior_mut = derive_struct_caps(
        &[CapMask::ALL],
        &[],
        TypeModifiers {
            has_interior_mut: true,
            ..TypeModifiers::default()
        },
    );
    assert!(
        u_interior_mut.is_send()
            && !u_interior_mut.is_pure_frozen()
            && !u_interior_mut.is_persisted()
    );

    let boxed_pure = derive_struct_caps(&[], &[t_pure], TypeModifiers::default());
    assert!(boxed_pure.is_pure_frozen() && boxed_pure.is_persisted());

    let boxed_mut = derive_struct_caps(&[], &[u_interior_mut], TypeModifiers::default());
    assert!(!boxed_mut.is_pure_frozen() && !boxed_mut.is_persisted() && boxed_mut.is_send());

    let secret_e = derive_struct_caps(
        &[CapMask::ALL],
        &[],
        TypeModifiers {
            is_secret: true,
            ..TypeModifiers::default()
        },
    );
    assert!(
        secret_e.is_send()
            && !secret_e.is_pure_frozen()
            && !secret_e.is_codec()
            && !secret_e.is_persisted()
            && !secret_e.is_copy()
    );

    let result_with_secret = derive_enum_caps(
        &[&[t_pure], &[secret_e]],
        &[t_pure, secret_e],
        TypeModifiers::default(),
    );
    assert!(
        !result_with_secret.is_pure_frozen()
            && !result_with_secret.is_persisted()
            && result_with_secret.is_send()
    );

    assert_eq!(
        CapLattice::check_secret_bound("Secret<ApiKey>", CapMask::PURE_FROZEN)
            .unwrap_err()
            .code,
        E_SEC_FORBIDDEN_IMPL
    );
    assert!(CapLattice::check_secret_bound("Secret<ApiKey>", CapMask::SEND).is_ok());
}

#[test]
fn derive_fn_caps_closures_and_secret_taint() {
    let pure_fn = derive_fn_caps(&[], false, false);
    assert!(
        pure_fn.is_copy()
            && pure_fn.is_send()
            && pure_fn.is_pure_frozen()
            && !pure_fn.is_codec()
            && !pure_fn.is_persisted()
    );

    let secret_fn = derive_fn_caps(&[], false, true);
    assert!(!secret_fn.is_pure_frozen() && secret_fn.is_send());

    let local_arena = derive_struct_caps(
        &[],
        &[],
        TypeModifiers {
            has_arena: true,
            ..TypeModifiers::default()
        },
    );
    let closure_with_arena = derive_fn_caps(&[CapMask::ALL, local_arena], true, false);
    assert!(!closure_with_arena.is_send() && !closure_with_arena.is_pure_frozen());
}
