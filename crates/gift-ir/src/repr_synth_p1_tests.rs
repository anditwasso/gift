// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `repr_synth` (part 1: integer reprs and wire tags).

use super::*;

fn wf(name: &str, tag: Option<u32>) -> WireFieldSpec {
    WireFieldSpec::new(name, tag)
}

#[test]
fn int_repr_narrowing_unsigned_and_signed_boundaries() {
    let cases = [
        (0, 100, IntRepr::U8),
        (-50, 50, IntRepr::I8),
        (0, 0, IntRepr::U8),
        (0, 255, IntRepr::U8),
        (0, 256, IntRepr::U16),
        (0, i128::from(u16::MAX), IntRepr::U16),
        (0, i128::from(u16::MAX) + 1, IntRepr::U32),
        (0, i128::from(u32::MAX), IntRepr::U32),
        (0, i128::from(u32::MAX) + 1, IntRepr::U64),
        (0, i128::from(u64::MAX), IntRepr::U64),
        (0, i128::from(u64::MAX) + 1, IntRepr::I128),
        (-128, 127, IntRepr::I8),
        (-128, 128, IntRepr::I16),
        (-129, 0, IntRepr::I16),
        (-1, 255, IntRepr::I16),
        (i128::from(i16::MIN), i128::from(i16::MAX), IntRepr::I16),
        (i128::from(i16::MIN) - 1, 0, IntRepr::I32),
        (i128::from(i32::MIN), i128::from(i32::MAX), IntRepr::I32),
        (i128::from(i32::MIN) - 1, 0, IntRepr::I64),
        (i128::from(i64::MIN), i128::from(i64::MAX), IntRepr::I64),
        (i128::from(i64::MIN) - 1, 0, IntRepr::I128),
        (i128::MIN, i128::MAX, IntRepr::I128),
        (10, 5, IntRepr::I128),
    ];
    for (lo, hi, expected) in cases {
        assert_eq!(synthesize_int_repr(lo, hi), expected);
    }
}

#[test]
fn int_repr_metadata_and_soundness() {
    for (repr, sz, name, signed) in [
        (IntRepr::U8, 1, "u8", false),
        (IntRepr::I8, 1, "i8", true),
        (IntRepr::U16, 2, "u16", false),
        (IntRepr::I16, 2, "i16", true),
        (IntRepr::U32, 4, "u32", false),
        (IntRepr::I32, 4, "i32", true),
        (IntRepr::U64, 8, "u64", false),
        (IntRepr::I64, 8, "i64", true),
        (IntRepr::I128, 16, "i128", true),
    ] {
        assert_eq!(
            (
                repr.size_bytes(),
                repr.align_bytes(),
                repr.rust_type_name(),
                repr.is_signed()
            ),
            (sz, sz, name, signed)
        );
        assert_eq!(repr.to_string(), name);
        assert!(repr.contains_interval(repr.min_value(), repr.max_value()));
        assert_eq!(
            synthesize_int_repr(repr.min_value(), repr.max_value()),
            repr
        );
    }
}

#[test]
fn wire_tags_auto_assign_and_preserve_prior_locks() {
    let v1 = synthesize_wire_tags(
        &[wf("age", None), wf("score", None), wf("level", None)],
        None,
    )
    .expect("v1");
    assert_eq!(
        v1,
        BTreeMap::from([("age".into(), 1), ("score".into(), 2), ("level".into(), 3)])
    );
    let v2 = synthesize_wire_tags(
        &[
            wf("level", None),
            wf("years", Some(2)),
            wf("age", None),
            wf("bonus", None),
        ],
        Some(&v1),
    )
    .expect("v2");
    assert_eq!(
        v2,
        BTreeMap::from([
            ("age".into(), 1),
            ("years".into(), 2),
            ("level".into(), 3),
            ("bonus".into(), 4)
        ])
    );
}

#[test]
fn wire_tags_skip_deleted_prior_lock_tags_for_untagged_fields() {
    let prior = BTreeMap::from([("removed_field".into(), 1), ("kept_field".into(), 2)]);
    let tags = synthesize_wire_tags(
        &[wf("kept_field", None), wf("new_untagged", None)],
        Some(&prior),
    )
    .expect("ok");
    assert_eq!(
        (tags.get("kept_field"), tags.get("new_untagged")),
        (Some(&2), Some(&3))
    );
}

#[test]
fn wire_tags_fill_lowest_unused_gaps() {
    let tags = synthesize_wire_tags(
        &[
            wf("a", None),
            wf("b", Some(3)),
            wf("c", None),
            wf("d", None),
        ],
        None,
    )
    .expect("ok");
    assert_eq!(
        tags,
        BTreeMap::from([
            ("a".into(), 1),
            ("b".into(), 3),
            ("c".into(), 2),
            ("d".into(), 4)
        ])
    );
}

#[test]
fn wire_tags_reject_duplicates_and_conflicts() {
    let prior = BTreeMap::from([("alpha".into(), 5)]);
    assert_eq!(
        synthesize_wire_tags(&[wf("x", Some(2)), wf("y", Some(2))], None),
        Err(ReprSynthError::DuplicateWireTag {
            tag: 2,
            first_field: "x".into(),
            second_field: "y".into()
        })
    );
    assert_eq!(
        synthesize_wire_tags(&[wf("alpha", None), wf("beta", Some(5))], Some(&prior)),
        Err(ReprSynthError::DuplicateWireTag {
            tag: 5,
            first_field: "alpha".into(),
            second_field: "beta".into()
        })
    );
    assert_eq!(
        synthesize_wire_tags(&[wf("alpha", Some(9))], Some(&prior)),
        Err(ReprSynthError::PriorLockConflict {
            field: "alpha".into(),
            prior_tag: 5,
            explicit_tag: 9
        })
    );
    assert_eq!(
        synthesize_wire_tags(&[wf("z", Some(0))], None),
        Err(ReprSynthError::ZeroWireTag { field: "z".into() })
    );
    assert_eq!(
        synthesize_wire_tags(&[wf("same", None), wf("same", None)], None),
        Err(ReprSynthError::DuplicateFieldName {
            field: "same".into()
        })
    );
}
