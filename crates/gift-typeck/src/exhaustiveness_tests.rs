// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `exhaustiveness`.

use super::*;

fn ctor(name: &str, args: Vec<Pattern>) -> Pattern {
    Pattern::Ctor(name.into(), args)
}
fn option_bool_type() -> ConstructorSet {
    ConstructorSet::enum_type(vec![
        ConstructorSpec::unit("None"),
        ConstructorSpec::new("Some", vec![ConstructorSet::bool()]),
    ])
}
fn color_type() -> ConstructorSet {
    ConstructorSet::enum_type(
        ["Red", "Green", "Blue"]
            .into_iter()
            .map(ConstructorSpec::unit)
            .collect(),
    )
}

#[test]
fn complete_bool_enum_and_int_range_matches() {
    let cases = [
        (
            ConstructorSet::bool(),
            vec![Pattern::Bool(true), Pattern::Bool(false)],
        ),
        (
            color_type(),
            vec![
                ctor("Red", vec![]),
                Pattern::Or(vec![ctor("Green", vec![]), ctor("Blue", vec![])]),
            ],
        ),
        (
            ConstructorSet::int_range(0, 10),
            vec![Pattern::IntRange(0, 4), Pattern::IntRange(5, 10)],
        ),
    ];
    for (scrutinee, arms) in cases {
        let r = check_match_exhaustiveness(&scrutinee, &arms);
        assert!(r.is_exhaustive && r.missing_witnesses.is_empty() && r.unreachable_arms.is_empty());
    }
}

#[test]
fn missing_enum_variants_produce_exact_witnesses() {
    let r = check_match_exhaustiveness(&color_type(), &[ctor("Red", vec![])]);
    assert!(!r.is_exhaustive && r.unreachable_arms.is_empty());
    assert_eq!(
        r.missing_witnesses,
        vec![ctor("Green", vec![]), ctor("Blue", vec![])]
    );
}

#[test]
fn nested_tuple_and_enum_missing_witnesses() {
    let scrutinee = ConstructorSet::tuple(vec![ConstructorSet::bool(), option_bool_type()]);
    let arms = vec![
        Pattern::Tuple(vec![Pattern::Bool(true), Pattern::Wildcard]),
        Pattern::Tuple(vec![Pattern::Bool(false), ctor("None", vec![])]),
        Pattern::Tuple(vec![
            Pattern::Bool(false),
            ctor("Some", vec![Pattern::Bool(true)]),
        ]),
    ];
    let r = check_match_exhaustiveness(&scrutinee, &arms);
    assert!(!r.is_exhaustive && r.unreachable_arms.is_empty());
    assert_eq!(
        r.missing_witnesses,
        vec![Pattern::Tuple(vec![
            Pattern::Bool(false),
            ctor("Some", vec![Pattern::Bool(false)])
        ])]
    );
    assert_eq!(r.missing_witnesses[0].to_string(), "(false, Some(false))");
}

#[test]
fn unreachable_and_redundant_arms_detected() {
    let r = check_match_exhaustiveness(
        &color_type(),
        &[
            ctor("Red", vec![]),
            ctor("Red", vec![]),
            Pattern::Wildcard,
            ctor("Blue", vec![]),
        ],
    );
    assert!(r.is_exhaustive && r.missing_witnesses.is_empty());
    assert_eq!(r.unreachable_arms, vec![1, 3]);
}

#[test]
fn int_range_gap_witnesses_and_subsumed_arm() {
    let r = check_match_exhaustiveness(
        &ConstructorSet::int_range(0, 10),
        &[
            Pattern::IntRange(0, 3),
            Pattern::IntRange(1, 2),
            Pattern::IntRange(7, 10),
        ],
    );
    assert!(!r.is_exhaustive);
    assert_eq!(r.unreachable_arms, vec![1]);
    assert_eq!(r.missing_witnesses, vec![Pattern::IntRange(4, 6)]);
}
