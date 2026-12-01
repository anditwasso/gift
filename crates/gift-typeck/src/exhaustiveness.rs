//! Maranget usefulness-matrix pattern exhaustiveness and reachability checker.
//! Pure Rust `std` only; uses `BTreeSet` for 100% deterministic witness ordering.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt;

const MAX_WITNESSES: usize = 64;

/// Pattern AST consumed by the Maranget usefulness matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Wildcard,
    Bool(bool),
    IntRange(i64, i64),
    Ctor(String, Vec<Pattern>),
    Tuple(Vec<Pattern>),
    Or(Vec<Pattern>),
}

fn fmt_joined(f: &mut fmt::Formatter<'_>, items: &[Pattern], sep: &str) -> fmt::Result {
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            f.write_str(sep)?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wildcard => f.write_str("_"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::IntRange(lo, hi) if lo == hi => write!(f, "{lo}"),
            Self::IntRange(lo, hi) => write!(f, "{lo}..={hi}"),
            Self::Ctor(name, args) => {
                f.write_str(name)?;
                if !args.is_empty() {
                    f.write_str("(")?;
                    fmt_joined(f, args, ", ")?;
                    f.write_str(")")?;
                }
                Ok(())
            }
            Self::Tuple(elems) => {
                f.write_str("(")?;
                fmt_joined(f, elems, ", ")?;
                if elems.len() == 1 {
                    f.write_str(",")?;
                }
                f.write_str(")")
            }
            Self::Or(alts) => fmt_joined(f, alts, " | "),
        }
    }
}

/// Specification of a single enum/ADT variant constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructorSpec {
    pub name: String,
    pub fields: Vec<ConstructorSet>,
}

impl ConstructorSpec {
    #[must_use]
    pub fn new(name: impl Into<String>, fields: Vec<ConstructorSet>) -> Self {
        Self {
            name: name.into(),
            fields,
        }
    }
    #[must_use]
    pub fn unit(name: impl Into<String>) -> Self {
        Self::new(name, Vec::new())
    }
    #[must_use]
    pub fn arity(&self) -> usize {
        self.fields.len()
    }
}

/// Complete domain of constructors for a scrutinee or sub-pattern position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstructorSet {
    Bool,
    IntRange { min: i64, max: i64 },
    Enum(Vec<ConstructorSpec>),
    Tuple(Vec<ConstructorSet>),
    Open,
}

impl ConstructorSet {
    #[must_use]
    pub const fn bool() -> Self {
        Self::Bool
    }
    #[must_use]
    pub const fn int_full() -> Self {
        Self::IntRange {
            min: i64::MIN,
            max: i64::MAX,
        }
    }
    #[must_use]
    pub const fn int_range(min: i64, max: i64) -> Self {
        Self::IntRange { min, max }
    }
    #[must_use]
    pub const fn enum_type(variants: Vec<ConstructorSpec>) -> Self {
        Self::Enum(variants)
    }
    #[must_use]
    pub const fn tuple(fields: Vec<Self>) -> Self {
        Self::Tuple(fields)
    }
    #[must_use]
    pub const fn open() -> Self {
        Self::Open
    }

    #[must_use]
    pub fn is_inhabited(&self) -> bool {
        match self {
            Self::Bool | Self::Open => true,
            Self::IntRange { min, max } => min <= max,
            Self::Tuple(fields) => fields.iter().all(Self::is_inhabited),
            Self::Enum(variants) => variants
                .iter()
                .any(|v| v.fields.iter().all(Self::is_inhabited)),
        }
    }
}

/// Result of running Maranget exhaustiveness and reachability analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExhaustivenessReport {
    pub is_exhaustive: bool,
    pub missing_witnesses: Vec<Pattern>,
    pub unreachable_arms: Vec<usize>,
}

/// Checks match arm exhaustiveness and detects unreachable/redundant arms.
#[must_use]
pub fn check_match_exhaustiveness(
    scrutinee: &ConstructorSet,
    arms: &[Pattern],
) -> ExhaustivenessReport {
    let mut matrix: Vec<Vec<Pattern>> = Vec::with_capacity(arms.len());
    let mut unreachable_arms = Vec::new();
    let col_tys = [scrutinee.clone()];
    for (idx, arm) in arms.iter().enumerate() {
        if usefulness_witnesses(&matrix, &col_tys, std::slice::from_ref(arm), 1).is_empty() {
            unreachable_arms.push(idx);
        } else {
            matrix.push(vec![arm.clone()]);
        }
    }
    let missing_witnesses: Vec<Pattern> =
        usefulness_witnesses(&matrix, &col_tys, &[Pattern::Wildcard], MAX_WITNESSES)
            .into_iter()
            .filter_map(|mut row| row.pop())
            .collect();
    ExhaustivenessReport {
        is_exhaustive: missing_witnesses.is_empty(),
        missing_witnesses,
        unreachable_arms,
    }
}

#[derive(Clone, Copy)]
enum HeadSpec<'a> {
    Bool(bool),
    Tuple(usize),
    Ctor(&'a str, usize),
    IntRange(i64, i64),
}

impl HeadSpec<'_> {
    const fn arity(self) -> usize {
        match self {
            Self::Bool(_) | Self::IntRange(_, _) => 0,
            Self::Tuple(n) | Self::Ctor(_, n) => n,
        }
    }
}

fn concat_slices<T: Clone>(head: &[T], tail: &[T]) -> Vec<T> {
    let mut out = Vec::with_capacity(head.len() + tail.len());
    out.extend_from_slice(head);
    out.extend_from_slice(tail);
    out
}

fn expand_col0(matrix: &[Vec<Pattern>]) -> Vec<Vec<Pattern>> {
    fn push(first: &Pattern, rest: &[Pattern], out: &mut Vec<Vec<Pattern>>) {
        match first {
            Pattern::Or(alts) => alts.iter().for_each(|a| push(a, rest, out)),
            Pattern::IntRange(lo, hi) if lo > hi => {}
            other => out.push(concat_slices(std::slice::from_ref(other), rest)),
        }
    }
    let mut out = Vec::with_capacity(matrix.len());
    for row in matrix {
        if let Some((first, rest)) = row.split_first() {
            push(first, rest, &mut out);
        }
    }
    out
}

fn default_matrix(expanded: &[Vec<Pattern>]) -> Vec<Vec<Pattern>> {
    expanded
        .iter()
        .filter(|r| matches!(r.first(), Some(Pattern::Wildcard)))
        .map(|r| r[1..].to_vec())
        .collect()
}

/// Unified Maranget matrix specialization `S(c, P)` for Bool, Tuple, Ctor, and IntRange.
fn specialize(expanded: &[Vec<Pattern>], head: HeadSpec<'_>) -> Vec<Vec<Pattern>> {
    let arity = head.arity();
    expanded
        .iter()
        .filter_map(|row| {
            let (first, rest) = row.split_first()?;
            match (first, head) {
                (Pattern::Wildcard, _) => {
                    Some(concat_slices(&vec![Pattern::Wildcard; arity], rest))
                }
                (Pattern::Bool(b), HeadSpec::Bool(t)) if *b == t => Some(rest.to_vec()),
                (Pattern::IntRange(a, b), HeadSpec::IntRange(lo, hi)) if *a <= lo && hi <= *b => {
                    Some(rest.to_vec())
                }
                (Pattern::Tuple(elems), HeadSpec::Tuple(n)) if elems.len() == n => {
                    Some(concat_slices(elems, rest))
                }
                (Pattern::Ctor(name, args), HeadSpec::Ctor(t, n))
                    if name == t && args.len() == n =>
                {
                    Some(concat_slices(args, rest))
                }
                _ => None,
            }
        })
        .collect()
}

fn wrap_witnesses(
    arity: usize,
    sub: Vec<Vec<Pattern>>,
    make: impl Fn(Vec<Pattern>) -> Pattern,
) -> Vec<Vec<Pattern>> {
    sub.into_iter()
        .map(|mut w| {
            let rest = w.split_off(arity);
            let mut full = Vec::with_capacity(1 + rest.len());
            full.push(make(w));
            full.extend(rest);
            full
        })
        .collect()
}

fn prepend_witnesses(head: Pattern, sub: Vec<Vec<Pattern>>) -> Vec<Vec<Pattern>> {
    wrap_witnesses(0, sub, |_| head.clone())
}

fn cartesian_prepend(
    heads: impl IntoIterator<Item = Pattern>,
    sub: &[Vec<Pattern>],
    limit: usize,
) -> Vec<Vec<Pattern>> {
    let mut acc = Vec::new();
    for head in heads {
        for w in sub {
            if acc.len() >= limit {
                return acc;
            }
            acc.push(concat_slices(std::slice::from_ref(&head), w));
        }
    }
    acc
}

fn recurse_product(
    expanded: &[Vec<Pattern>],
    head: HeadSpec<'_>,
    tys: (&[ConstructorSet], &[ConstructorSet]),
    q: (&[Pattern], &[Pattern]),
    limit: usize,
    make: impl Fn(Vec<Pattern>) -> Pattern,
) -> Vec<Vec<Pattern>> {
    let spec = specialize(expanded, head);
    let sub = usefulness_witnesses(
        &spec,
        &concat_slices(tys.0, tys.1),
        &concat_slices(q.0, q.1),
        limit,
    );
    wrap_witnesses(head.arity(), sub, make)
}

fn specialize_int_intervals(
    expanded: &[Vec<Pattern>],
    intervals: Vec<(i64, i64)>,
    tys_rest: &[ConstructorSet],
    q_rest: &[Pattern],
    limit: usize,
) -> Vec<Vec<Pattern>> {
    let mut acc = Vec::new();
    for (sub_lo, sub_hi) in intervals {
        if acc.len() >= limit {
            break;
        }
        let spec = specialize(expanded, HeadSpec::IntRange(sub_lo, sub_hi));
        let sub = usefulness_witnesses(&spec, tys_rest, q_rest, limit - acc.len());
        acc.extend(prepend_witnesses(Pattern::IntRange(sub_lo, sub_hi), sub));
    }
    acc
}

/// Core Maranget `U_rec(P, q)` witness generator.
fn usefulness_witnesses(
    matrix: &[Vec<Pattern>],
    tys: &[ConstructorSet],
    q: &[Pattern],
    limit: usize,
) -> Vec<Vec<Pattern>> {
    if limit == 0 {
        return Vec::new();
    }
    if q.is_empty() {
        return if matrix.is_empty() {
            vec![Vec::new()]
        } else {
            Vec::new()
        };
    }
    if !tys[0].is_inhabited() {
        return Vec::new();
    }

    let ((q0, q_rest), (ty0, tys_rest)) = ((&q[0], &q[1..]), (&tys[0], &tys[1..]));
    match q0 {
        Pattern::Or(alts) => {
            let mut acc = Vec::new();
            let mut ext = matrix.to_vec();
            for alt in alts {
                if acc.len() >= limit {
                    break;
                }
                let alt_q = concat_slices(std::slice::from_ref(alt), q_rest);
                acc.extend(usefulness_witnesses(&ext, tys, &alt_q, limit - acc.len()));
                ext.push(alt_q);
            }
            acc
        }
        Pattern::Bool(b) => {
            let spec = specialize(&expand_col0(matrix), HeadSpec::Bool(*b));
            prepend_witnesses(
                Pattern::Bool(*b),
                usefulness_witnesses(&spec, tys_rest, q_rest, limit),
            )
        }
        Pattern::Tuple(elems) => {
            let ft = match ty0 {
                ConstructorSet::Tuple(ft) if ft.len() == elems.len() => ft.clone(),
                _ => vec![ConstructorSet::Open; elems.len()],
            };
            recurse_product(
                &expand_col0(matrix),
                HeadSpec::Tuple(elems.len()),
                (&ft, tys_rest),
                (elems, q_rest),
                limit,
                Pattern::Tuple,
            )
        }
        Pattern::Ctor(name, args) => {
            let ft = match ty0 {
                ConstructorSet::Enum(vs) => vs.iter().find(|v| v.name == *name).map_or_else(
                    || vec![ConstructorSet::Open; args.len()],
                    |v| v.fields.clone(),
                ),
                _ => vec![ConstructorSet::Open; args.len()],
            };
            recurse_product(
                &expand_col0(matrix),
                HeadSpec::Ctor(name, args.len()),
                (&ft, tys_rest),
                (args, q_rest),
                limit,
                |a| Pattern::Ctor(name.clone(), a),
            )
        }
        Pattern::IntRange(q_lo, q_hi) => {
            let (lo, hi) = match *ty0 {
                ConstructorSet::IntRange { min, max } => ((*q_lo).max(min), (*q_hi).min(max)),
                _ => (*q_lo, *q_hi),
            };
            if lo > hi {
                return Vec::new();
            }
            let expanded = expand_col0(matrix);
            let intervals = partition_intervals(&expanded, lo, hi);
            specialize_int_intervals(&expanded, intervals, tys_rest, q_rest, limit)
        }
        Pattern::Wildcard => wildcard_witnesses(&expand_col0(matrix), ty0, tys_rest, q_rest, limit),
    }
}

fn wildcard_witnesses(
    expanded: &[Vec<Pattern>],
    ty0: &ConstructorSet,
    tys_rest: &[ConstructorSet],
    q_rest: &[Pattern],
    limit: usize,
) -> Vec<Vec<Pattern>> {
    match ty0 {
        ConstructorSet::Tuple(ft) => recurse_product(
            expanded,
            HeadSpec::Tuple(ft.len()),
            (ft, tys_rest),
            (&vec![Pattern::Wildcard; ft.len()], q_rest),
            limit,
            Pattern::Tuple,
        ),
        ConstructorSet::Bool => {
            let saw_false = expanded
                .iter()
                .any(|r| matches!(r[0], Pattern::Bool(false)));
            let saw_true = expanded.iter().any(|r| matches!(r[0], Pattern::Bool(true)));
            if saw_false && saw_true {
                let mut acc = Vec::new();
                for b in [false, true] {
                    if acc.len() >= limit {
                        break;
                    }
                    let spec = specialize(expanded, HeadSpec::Bool(b));
                    acc.extend(prepend_witnesses(
                        Pattern::Bool(b),
                        usefulness_witnesses(&spec, tys_rest, q_rest, limit - acc.len()),
                    ));
                }
                acc
            } else {
                let sub = usefulness_witnesses(&default_matrix(expanded), tys_rest, q_rest, limit);
                let head = if !saw_false && !saw_true {
                    Pattern::Wildcard
                } else {
                    Pattern::Bool(!saw_true)
                };
                prepend_witnesses(head, sub)
            }
        }
        ConstructorSet::Enum(variants) => {
            let inhabited: Vec<&ConstructorSpec> = variants
                .iter()
                .filter(|v| v.fields.iter().all(ConstructorSet::is_inhabited))
                .collect();
            if inhabited.is_empty() {
                return Vec::new();
            }
            let present: BTreeSet<&str> = expanded
                .iter()
                .filter_map(|r| match &r[0] {
                    Pattern::Ctor(name, _) => Some(name.as_str()),
                    _ => None,
                })
                .collect();

            if inhabited.iter().all(|v| present.contains(v.name.as_str())) {
                let mut acc = Vec::new();
                for v in inhabited {
                    if acc.len() >= limit {
                        break;
                    }
                    let arity = v.arity();
                    acc.extend(recurse_product(
                        expanded,
                        HeadSpec::Ctor(&v.name, arity),
                        (&v.fields, tys_rest),
                        (&vec![Pattern::Wildcard; arity], q_rest),
                        limit - acc.len(),
                        |a| Pattern::Ctor(v.name.clone(), a),
                    ));
                }
                acc
            } else {
                let sub = usefulness_witnesses(&default_matrix(expanded), tys_rest, q_rest, limit);
                if present.is_empty() {
                    prepend_witnesses(Pattern::Wildcard, sub)
                } else {
                    let missing = inhabited
                        .into_iter()
                        .filter(|v| !present.contains(v.name.as_str()))
                        .map(|v| Pattern::Ctor(v.name.clone(), vec![Pattern::Wildcard; v.arity()]));
                    cartesian_prepend(missing, &sub, limit)
                }
            }
        }
        ConstructorSet::IntRange { min, max } => {
            if min > max {
                return Vec::new();
            }
            let intervals = partition_intervals(expanded, *min, *max);
            let has_any_range = expanded
                .iter()
                .any(|r| matches!(r[0], Pattern::IntRange(..)));
            let mut uncovered: Vec<(i64, i64)> = Vec::new();
            for &(sub_lo, sub_hi) in &intervals {
                let covered = expanded
                    .iter()
                    .any(|r| matches!(r[0], Pattern::IntRange(a, b) if a <= sub_lo && sub_hi <= b));
                if !covered {
                    if let Some(last) = uncovered.last_mut()
                        && i128::from(last.1) + 1 == i128::from(sub_lo)
                    {
                        last.1 = sub_hi;
                    } else {
                        uncovered.push((sub_lo, sub_hi));
                    }
                }
            }
            if uncovered.is_empty() {
                specialize_int_intervals(expanded, intervals, tys_rest, q_rest, limit)
            } else {
                let sub = usefulness_witnesses(&default_matrix(expanded), tys_rest, q_rest, limit);
                if !has_any_range {
                    prepend_witnesses(Pattern::Wildcard, sub)
                } else {
                    cartesian_prepend(
                        uncovered
                            .into_iter()
                            .map(|(lo, hi)| Pattern::IntRange(lo, hi)),
                        &sub,
                        limit,
                    )
                }
            }
        }
        ConstructorSet::Open => prepend_witnesses(
            Pattern::Wildcard,
            usefulness_witnesses(&default_matrix(expanded), tys_rest, q_rest, limit),
        ),
    }
}

fn partition_intervals(expanded: &[Vec<Pattern>], lo: i64, hi: i64) -> Vec<(i64, i64)> {
    let (lo128, hi_excl) = (i128::from(lo), i128::from(hi) + 1);
    let mut cuts = vec![lo128, hi_excl];
    for row in expanded {
        if let Pattern::IntRange(a, b) = row[0]
            && a <= b
        {
            let (a128, b_excl) = (i128::from(a).max(lo128), (i128::from(b) + 1).min(hi_excl));
            if a128 < b_excl {
                cuts.extend([a128, b_excl]);
            }
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter(|w| w[0] < w[1])
        .map(|w| (w[0] as i64, (w[1] - 1) as i64))
        .collect()
}

#[cfg(test)]
mod tests {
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
            assert!(
                r.is_exhaustive && r.missing_witnesses.is_empty() && r.unreachable_arms.is_empty()
            );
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
}
