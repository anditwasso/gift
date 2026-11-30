//! Maranget usefulness-matrix pattern exhaustiveness and reachability checker.
//!
//! Implements Luc Maranget's *"Warnings for pattern matching"* (JFP 2007)
//! usefulness algorithm over `Pattern` (`Wildcard`, `Bool`, `IntRange`,
//! `Ctor`, `Tuple`, `Or`) and `ConstructorSet`, returning both missing witness
//! counterexamples and unreachable/redundant arm indices.
//!
//! Pure Rust `std` only; uses `BTreeSet` (never `HashSet`) for 100%
//! deterministic witness ordering across platforms.

use std::collections::BTreeSet;
use std::fmt;

/// Upper bound on collected missing counterexample witnesses to guard against
/// exponential Cartesian blowup on pathological nested matches.
const MAX_WITNESSES: usize = 64;

/// Pattern AST consumed by the Maranget usefulness matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// Matches any value (`_`).
    Wildcard,
    /// Boolean literal (`true` or `false`).
    Bool(bool),
    /// Inclusive integer range (`lo..=hi`). Empty if `lo > hi`.
    IntRange(i64, i64),
    /// Algebraic constructor / enum variant (`Name(p1, ..., pk)`).
    Ctor(String, Vec<Pattern>),
    /// Fixed-arity tuple pattern (`(p1, ..., pk)`).
    Tuple(Vec<Pattern>),
    /// Disjunction of alternative patterns (`p1 | p2 | ...`).
    Or(Vec<Pattern>),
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
                    for (idx, arg) in args.iter().enumerate() {
                        if idx > 0 {
                            f.write_str(", ")?;
                        }
                        write!(f, "{arg}")?;
                    }
                    f.write_str(")")?;
                }
                Ok(())
            }
            Self::Tuple(elems) => {
                f.write_str("(")?;
                for (idx, elem) in elems.iter().enumerate() {
                    if idx > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{elem}")?;
                }
                if elems.len() == 1 {
                    f.write_str(",")?;
                }
                f.write_str(")")
            }
            Self::Or(alts) => {
                for (idx, alt) in alts.iter().enumerate() {
                    if idx > 0 {
                        f.write_str(" | ")?;
                    }
                    write!(f, "{alt}")?;
                }
                Ok(())
            }
        }
    }
}

/// Specification of a single enum/ADT variant constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructorSpec {
    /// Variant name (e.g. `"Some"`, `"None"`, `"Ok"`, `"Err"`).
    pub name: String,
    /// Constructor sets for each positional payload field.
    pub fields: Vec<ConstructorSet>,
}

impl ConstructorSpec {
    /// Creates a constructor specification with payload field types.
    #[must_use]
    pub fn new(name: impl Into<String>, fields: Vec<ConstructorSet>) -> Self {
        Self {
            name: name.into(),
            fields,
        }
    }

    /// Creates a nullary (0-argument) constructor specification.
    #[must_use]
    pub fn unit(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            fields: Vec::new(),
        }
    }

    /// Returns the arity of this constructor.
    #[must_use]
    pub fn arity(&self) -> usize {
        self.fields.len()
    }
}

/// Complete domain of constructors for a scrutinee or sub-pattern position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstructorSet {
    /// Boolean domain (`{false, true}`).
    Bool,
    /// Bounded inclusive integer domain (`min..=max`).
    IntRange { min: i64, max: i64 },
    /// Closed sum / enum type with a fixed finite set of variants.
    Enum(Vec<ConstructorSpec>),
    /// Fixed-arity product / tuple type.
    Tuple(Vec<ConstructorSet>),
    /// Open / infinite domain (only a wildcard makes it complete).
    Open,
}

impl ConstructorSet {
    /// Boolean constructor set.
    #[must_use]
    pub const fn bool() -> Self {
        Self::Bool
    }

    /// Full 64-bit signed integer domain (`i64::MIN..=i64::MAX`).
    #[must_use]
    pub const fn int_full() -> Self {
        Self::IntRange {
            min: i64::MIN,
            max: i64::MAX,
        }
    }

    /// Bounded inclusive integer domain (`min..=max`).
    #[must_use]
    pub const fn int_range(min: i64, max: i64) -> Self {
        Self::IntRange { min, max }
    }

    /// Closed enum / ADT constructor set.
    #[must_use]
    pub const fn enum_type(variants: Vec<ConstructorSpec>) -> Self {
        Self::Enum(variants)
    }

    /// Product / tuple constructor set.
    #[must_use]
    pub const fn tuple(fields: Vec<Self>) -> Self {
        Self::Tuple(fields)
    }

    /// Open / non-enumerable domain.
    #[must_use]
    pub const fn open() -> Self {
        Self::Open
    }

    /// Returns `true` iff this constructor set has at least one inhabitant.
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
    /// `true` iff `missing_witnesses` is empty (every inhabitant is matched).
    pub is_exhaustive: bool,
    /// Concrete counterexample patterns not covered by any arm.
    pub missing_witnesses: Vec<Pattern>,
    /// 0-based indices of arms that can never match because earlier arms
    /// (or empty patterns) already subsume them.
    pub unreachable_arms: Vec<usize>,
}

/// Checks match arm exhaustiveness and detects unreachable/redundant arms using
/// Maranget's usefulness matrix algorithm.
#[must_use]
pub fn check_match_exhaustiveness(
    scrutinee: &ConstructorSet,
    arms: &[Pattern],
) -> ExhaustivenessReport {
    let mut matrix: Vec<Vec<Pattern>> = Vec::with_capacity(arms.len());
    let mut unreachable_arms = Vec::new();
    let col_tys = [scrutinee.clone()];

    for (idx, arm) in arms.iter().enumerate() {
        let query = [arm.clone()];
        let witnesses = usefulness_witnesses(&matrix, &col_tys, &query, 1);
        if witnesses.is_empty() {
            unreachable_arms.push(idx);
        } else {
            matrix.push(vec![arm.clone()]);
        }
    }

    let raw_missing = usefulness_witnesses(&matrix, &col_tys, &[Pattern::Wildcard], MAX_WITNESSES);
    let missing_witnesses: Vec<Pattern> = raw_missing
        .into_iter()
        .filter_map(|mut row| row.pop())
        .collect();

    ExhaustivenessReport {
        is_exhaustive: missing_witnesses.is_empty(),
        missing_witnesses,
        unreachable_arms,
    }
}

/// Expands top-level `Pattern::Or` in column 0 of `matrix` and drops rows whose
/// column 0 is an empty `IntRange(lo, hi)` (`lo > hi`) or empty `Or([])`.
fn expand_col0(matrix: &[Vec<Pattern>]) -> Vec<Vec<Pattern>> {
    let mut out = Vec::with_capacity(matrix.len());
    for row in matrix {
        if let Some((first, rest)) = row.split_first() {
            push_expanded_col0(first, rest, &mut out);
        }
    }
    out
}

fn push_expanded_col0(first: &Pattern, rest: &[Pattern], out: &mut Vec<Vec<Pattern>>) {
    match first {
        Pattern::Or(alts) => {
            for alt in alts {
                push_expanded_col0(alt, rest, out);
            }
        }
        Pattern::IntRange(lo, hi) if lo > hi => {}
        other => {
            let mut row = Vec::with_capacity(1 + rest.len());
            row.push(other.clone());
            row.extend_from_slice(rest);
            out.push(row);
        }
    }
}

/// Core Maranget `U_rec(P, q)` witness generator.
///
/// Returns up to `limit` witness vectors `w` (each of length `q.len()`) matched
/// by `q` and not matched by any row of `matrix`.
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

    // If any remaining column is uninhabited, no witness can exist.
    if !tys[0].is_inhabited() {
        return Vec::new();
    }

    let q0 = &q[0];
    let q_rest = &q[1..];
    let ty0 = &tys[0];
    let tys_rest = &tys[1..];

    match q0 {
        Pattern::Or(alts) => {
            let mut acc = Vec::new();
            let mut extended_matrix = matrix.to_vec();
            for alt in alts {
                if acc.len() >= limit {
                    break;
                }
                let mut alt_q = Vec::with_capacity(q.len());
                alt_q.push(alt.clone());
                alt_q.extend_from_slice(q_rest);
                let found = usefulness_witnesses(
                    &extended_matrix,
                    tys,
                    &alt_q,
                    limit - acc.len(),
                );
                acc.extend(found);
                extended_matrix.push(alt_q);
            }
            acc
        }

        Pattern::Bool(b) => {
            let expanded = expand_col0(matrix);
            let spec = specialize_bool(&expanded, *b);
            let sub = usefulness_witnesses(&spec, tys_rest, q_rest, limit);
            prepend_to_witnesses(Pattern::Bool(*b), sub)
        }

        Pattern::Tuple(elems) => {
            let field_tys = match ty0 {
                ConstructorSet::Tuple(ft) if ft.len() == elems.len() => ft.clone(),
                _ => vec![ConstructorSet::Open; elems.len()],
            };
            let expanded = expand_col0(matrix);
            let spec = specialize_tuple(&expanded, elems.len());
            let mut next_tys = field_tys;
            next_tys.extend_from_slice(tys_rest);
            let mut next_q = elems.clone();
            next_q.extend_from_slice(q_rest);
            let sub = usefulness_witnesses(&spec, &next_tys, &next_q, limit);
            wrap_tuple_witnesses(elems.len(), sub)
        }

        Pattern::Ctor(name, args) => {
            let field_tys = match ty0 {
                ConstructorSet::Enum(variants) => variants
                    .iter()
                    .find(|v| v.name == *name)
                    .map(|v| v.fields.clone())
                    .unwrap_or_else(|| vec![ConstructorSet::Open; args.len()]),
                _ => vec![ConstructorSet::Open; args.len()],
            };
            let expanded = expand_col0(matrix);
            let spec = specialize_ctor(&expanded, name, args.len());
            let mut next_tys = field_tys;
            next_tys.extend_from_slice(tys_rest);
            let mut next_q = args.clone();
            next_q.extend_from_slice(q_rest);
            let sub = usefulness_witnesses(&spec, &next_tys, &next_q, limit);
            wrap_ctor_witnesses(name, args.len(), sub)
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
            let mut acc = Vec::new();
            for (sub_lo, sub_hi) in intervals {
                if acc.len() >= limit {
                    break;
                }
                let spec = specialize_int_range(&expanded, sub_lo, sub_hi);
                let sub = usefulness_witnesses(&spec, tys_rest, q_rest, limit - acc.len());
                acc.extend(prepend_to_witnesses(Pattern::IntRange(sub_lo, sub_hi), sub));
            }
            acc
        }

        Pattern::Wildcard => {
            let expanded = expand_col0(matrix);
            wildcard_witnesses(&expanded, ty0, tys_rest, q_rest, limit)
        }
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
        ConstructorSet::Tuple(field_tys) => {
            let arity = field_tys.len();
            let spec = specialize_tuple(expanded, arity);
            let mut next_tys = field_tys.clone();
            next_tys.extend_from_slice(tys_rest);
            let mut next_q = vec![Pattern::Wildcard; arity];
            next_q.extend_from_slice(q_rest);
            let sub = usefulness_witnesses(&spec, &next_tys, &next_q, limit);
            wrap_tuple_witnesses(arity, sub)
        }

        ConstructorSet::Bool => {
            let mut saw_false = false;
            let mut saw_true = false;
            for row in expanded {
                match row[0] {
                    Pattern::Bool(false) => saw_false = true,
                    Pattern::Bool(true) => saw_true = true,
                    _ => {}
                }
            }

            if saw_false && saw_true {
                let mut acc = Vec::new();
                for b in [false, true] {
                    if acc.len() >= limit {
                        break;
                    }
                    let spec = specialize_bool(expanded, b);
                    let sub = usefulness_witnesses(&spec, tys_rest, q_rest, limit - acc.len());
                    acc.extend(prepend_to_witnesses(Pattern::Bool(b), sub));
                }
                acc
            } else {
                let def = default_matrix(expanded);
                let sub = usefulness_witnesses(&def, tys_rest, q_rest, limit);
                if !saw_false && !saw_true {
                    prepend_to_witnesses(Pattern::Wildcard, sub)
                } else {
                    let missing = !saw_true;
                    prepend_to_witnesses(Pattern::Bool(missing), sub)
                }
            }
        }

        ConstructorSet::Enum(variants) => {
            let inhabited_variants: Vec<&ConstructorSpec> = variants
                .iter()
                .filter(|v| v.fields.iter().all(ConstructorSet::is_inhabited))
                .collect();
            if inhabited_variants.is_empty() {
                return Vec::new();
            }

            let mut present: BTreeSet<&str> = BTreeSet::new();
            for row in expanded {
                if let Pattern::Ctor(name, _) = &row[0] {
                    present.insert(name.as_str());
                }
            }

            let all_present = inhabited_variants
                .iter()
                .all(|v| present.contains(v.name.as_str()));

            if all_present {
                let mut acc = Vec::new();
                for v in inhabited_variants {
                    if acc.len() >= limit {
                        break;
                    }
                    let arity = v.arity();
                    let spec = specialize_ctor(expanded, &v.name, arity);
                    let mut next_tys = v.fields.clone();
                    next_tys.extend_from_slice(tys_rest);
                    let mut next_q = vec![Pattern::Wildcard; arity];
                    next_q.extend_from_slice(q_rest);
                    let sub =
                        usefulness_witnesses(&spec, &next_tys, &next_q, limit - acc.len());
                    acc.extend(wrap_ctor_witnesses(&v.name, arity, sub));
                }
                acc
            } else {
                let def = default_matrix(expanded);
                let sub = usefulness_witnesses(&def, tys_rest, q_rest, limit);
                if present.is_empty() {
                    prepend_to_witnesses(Pattern::Wildcard, sub)
                } else {
                    let mut acc = Vec::new();
                    for v in inhabited_variants {
                        if present.contains(v.name.as_str()) {
                            continue;
                        }
                        let pat = Pattern::Ctor(
                            v.name.clone(),
                            vec![Pattern::Wildcard; v.arity()],
                        );
                        for w in &sub {
                            if acc.len() >= limit {
                                return acc;
                            }
                            let mut full = Vec::with_capacity(1 + w.len());
                            full.push(pat.clone());
                            full.extend_from_slice(w);
                            acc.push(full);
                        }
                    }
                    acc
                }
            }
        }

        ConstructorSet::IntRange { min, max } => {
            if min > max {
                return Vec::new();
            }
            let intervals = partition_intervals(expanded, *min, *max);
            let mut has_any_range = false;
            for row in expanded {
                if matches!(row[0], Pattern::IntRange(..)) {
                    has_any_range = true;
                    break;
                }
            }

            let mut uncovered: Vec<(i64, i64)> = Vec::new();
            for &(sub_lo, sub_hi) in &intervals {
                let covered_by_range = expanded.iter().any(|row| {
                    matches!(row[0], Pattern::IntRange(a, b) if a <= sub_lo && sub_hi <= b)
                });
                if !covered_by_range {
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
                // Complete partition of [min, max] by explicit integer ranges.
                let mut acc = Vec::new();
                for (sub_lo, sub_hi) in intervals {
                    if acc.len() >= limit {
                        break;
                    }
                    let spec = specialize_int_range(expanded, sub_lo, sub_hi);
                    let sub = usefulness_witnesses(&spec, tys_rest, q_rest, limit - acc.len());
                    acc.extend(prepend_to_witnesses(Pattern::IntRange(sub_lo, sub_hi), sub));
                }
                acc
            } else {
                let def = default_matrix(expanded);
                let sub = usefulness_witnesses(&def, tys_rest, q_rest, limit);
                if !has_any_range {
                    prepend_to_witnesses(Pattern::Wildcard, sub)
                } else {
                    let mut acc = Vec::new();
                    for (g_lo, g_hi) in uncovered {
                        for w in &sub {
                            if acc.len() >= limit {
                                return acc;
                            }
                            let mut full = Vec::with_capacity(1 + w.len());
                            full.push(Pattern::IntRange(g_lo, g_hi));
                            full.extend_from_slice(w);
                            acc.push(full);
                        }
                    }
                    acc
                }
            }
        }

        ConstructorSet::Open => {
            let def = default_matrix(expanded);
            let sub = usefulness_witnesses(&def, tys_rest, q_rest, limit);
            prepend_to_witnesses(Pattern::Wildcard, sub)
        }
    }
}

/// Default matrix `D(P)`: keeps rows whose column 0 is `Wildcard` and drops column 0.
fn default_matrix(expanded: &[Vec<Pattern>]) -> Vec<Vec<Pattern>> {
    expanded
        .iter()
        .filter_map(|row| match row.first()? {
            Pattern::Wildcard => Some(row[1..].to_vec()),
            _ => None,
        })
        .collect()
}

/// Specializes `expanded` for `Bool(target)`.
fn specialize_bool(expanded: &[Vec<Pattern>], target: bool) -> Vec<Vec<Pattern>> {
    expanded
        .iter()
        .filter_map(|row| match row.first()? {
            Pattern::Bool(b) if *b == target => Some(row[1..].to_vec()),
            Pattern::Wildcard => Some(row[1..].to_vec()),
            _ => None,
        })
        .collect()
}

/// Specializes `expanded` for `Tuple` of `arity`.
fn specialize_tuple(expanded: &[Vec<Pattern>], arity: usize) -> Vec<Vec<Pattern>> {
    expanded
        .iter()
        .filter_map(|row| match row.first()? {
            Pattern::Tuple(elems) if elems.len() == arity => {
                let mut next = Vec::with_capacity(arity + row.len() - 1);
                next.extend_from_slice(elems);
                next.extend_from_slice(&row[1..]);
                Some(next)
            }
            Pattern::Wildcard => {
                let mut next = Vec::with_capacity(arity + row.len() - 1);
                next.resize(arity, Pattern::Wildcard);
                next.extend_from_slice(&row[1..]);
                Some(next)
            }
            _ => None,
        })
        .collect()
}

/// Specializes `expanded` for `Ctor(target_name, arity)`.
fn specialize_ctor(expanded: &[Vec<Pattern>], target_name: &str, arity: usize) -> Vec<Vec<Pattern>> {
    expanded
        .iter()
        .filter_map(|row| match row.first()? {
            Pattern::Ctor(name, args) if name == target_name && args.len() == arity => {
                let mut next = Vec::with_capacity(arity + row.len() - 1);
                next.extend_from_slice(args);
                next.extend_from_slice(&row[1..]);
                Some(next)
            }
            Pattern::Wildcard => {
                let mut next = Vec::with_capacity(arity + row.len() - 1);
                next.resize(arity, Pattern::Wildcard);
                next.extend_from_slice(&row[1..]);
                Some(next)
            }
            _ => None,
        })
        .collect()
}

/// Specializes `expanded` for an elementary integer interval `[sub_lo, sub_hi]`.
fn specialize_int_range(expanded: &[Vec<Pattern>], sub_lo: i64, sub_hi: i64) -> Vec<Vec<Pattern>> {
    expanded
        .iter()
        .filter_map(|row| match row.first()? {
            Pattern::IntRange(a, b) if *a <= sub_lo && sub_hi <= *b => Some(row[1..].to_vec()),
            Pattern::Wildcard => Some(row[1..].to_vec()),
            _ => None,
        })
        .collect()
}

/// Partitions `[lo, hi]` into elementary disjoint closed intervals induced by
/// all `IntRange(a, b)` patterns in column 0 of `expanded`.
fn partition_intervals(expanded: &[Vec<Pattern>], lo: i64, hi: i64) -> Vec<(i64, i64)> {
    let lo128 = i128::from(lo);
    let hi_excl = i128::from(hi) + 1;
    let mut cuts: Vec<i128> = vec![lo128, hi_excl];

    for row in expanded {
        if let Pattern::IntRange(a, b) = row[0] {
            if a > b {
                continue;
            }
            let a128 = i128::from(a).max(lo128);
            let b_excl = (i128::from(b) + 1).min(hi_excl);
            if a128 < b_excl {
                cuts.push(a128);
                cuts.push(b_excl);
            }
        }
    }

    cuts.sort_unstable();
    cuts.dedup();

    let mut intervals = Vec::with_capacity(cuts.len().saturating_sub(1));
    for pair in cuts.windows(2) {
        let start = pair[0];
        let end_excl = pair[1];
        if start < end_excl {
            intervals.push((start as i64, (end_excl - 1) as i64));
        }
    }
    intervals
}

fn prepend_to_witnesses(head: Pattern, sub: Vec<Vec<Pattern>>) -> Vec<Vec<Pattern>> {
    sub.into_iter()
        .map(|mut w| {
            let mut full = Vec::with_capacity(1 + w.len());
            full.push(head.clone());
            full.append(&mut w);
            full
        })
        .collect()
}

fn wrap_tuple_witnesses(arity: usize, sub: Vec<Vec<Pattern>>) -> Vec<Vec<Pattern>> {
    sub.into_iter()
        .map(|mut w| {
            let rest = w.split_off(arity);
            let mut full = Vec::with_capacity(1 + rest.len());
            full.push(Pattern::Tuple(w));
            full.extend(rest);
            full
        })
        .collect()
}

fn wrap_ctor_witnesses(name: &str, arity: usize, sub: Vec<Vec<Pattern>>) -> Vec<Vec<Pattern>> {
    sub.into_iter()
        .map(|mut w| {
            let rest = w.split_off(arity);
            let mut full = Vec::with_capacity(1 + rest.len());
            full.push(Pattern::Ctor(name.to_owned(), w));
            full.extend(rest);
            full
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option_bool_type() -> ConstructorSet {
        ConstructorSet::enum_type(vec![
            ConstructorSpec::unit("None"),
            ConstructorSpec::new("Some", vec![ConstructorSet::bool()]),
        ])
    }

    fn color_type() -> ConstructorSet {
        ConstructorSet::enum_type(vec![
            ConstructorSpec::unit("Red"),
            ConstructorSpec::unit("Green"),
            ConstructorSpec::unit("Blue"),
        ])
    }

    #[test]
    fn complete_bool_enum_and_int_range_matches() {
        let report_bool = check_match_exhaustiveness(
            &ConstructorSet::bool(),
            &[Pattern::Bool(true), Pattern::Bool(false)],
        );
        assert!(report_bool.is_exhaustive);
        assert!(report_bool.missing_witnesses.is_empty());
        assert!(report_bool.unreachable_arms.is_empty());

        let report_enum = check_match_exhaustiveness(
            &color_type(),
            &[
                Pattern::Ctor("Red".into(), vec![]),
                Pattern::Or(vec![
                    Pattern::Ctor("Green".into(), vec![]),
                    Pattern::Ctor("Blue".into(), vec![]),
                ]),
            ],
        );
        assert!(report_enum.is_exhaustive);
        assert!(report_enum.missing_witnesses.is_empty());
        assert!(report_enum.unreachable_arms.is_empty());

        let report_int = check_match_exhaustiveness(
            &ConstructorSet::int_range(0, 10),
            &[Pattern::IntRange(0, 4), Pattern::IntRange(5, 10)],
        );
        assert!(report_int.is_exhaustive);
        assert!(report_int.missing_witnesses.is_empty());
        assert!(report_int.unreachable_arms.is_empty());
    }

    #[test]
    fn missing_enum_variants_produce_exact_witnesses() {
        let report = check_match_exhaustiveness(
            &color_type(),
            &[Pattern::Ctor("Red".into(), vec![])],
        );
        assert!(!report.is_exhaustive);
        assert!(report.unreachable_arms.is_empty());
        assert_eq!(
            report.missing_witnesses,
            vec![
                Pattern::Ctor("Green".into(), vec![]),
                Pattern::Ctor("Blue".into(), vec![]),
            ]
        );
    }

    #[test]
    fn nested_tuple_and_enum_missing_witnesses() {
        // Scrutinee: (bool, Option<bool>)
        let scrutinee = ConstructorSet::tuple(vec![ConstructorSet::bool(), option_bool_type()]);

        // Arms cover:
        //   (true, _)
        //   (false, None)
        //   (false, Some(true))
        // Missing exactly: (false, Some(false))
        let arms = vec![
            Pattern::Tuple(vec![Pattern::Bool(true), Pattern::Wildcard]),
            Pattern::Tuple(vec![
                Pattern::Bool(false),
                Pattern::Ctor("None".into(), vec![]),
            ]),
            Pattern::Tuple(vec![
                Pattern::Bool(false),
                Pattern::Ctor("Some".into(), vec![Pattern::Bool(true)]),
            ]),
        ];

        let report = check_match_exhaustiveness(&scrutinee, &arms);
        assert!(!report.is_exhaustive);
        assert!(report.unreachable_arms.is_empty());
        assert_eq!(
            report.missing_witnesses,
            vec![Pattern::Tuple(vec![
                Pattern::Bool(false),
                Pattern::Ctor("Some".into(), vec![Pattern::Bool(false)]),
            ])]
        );
        assert_eq!(report.missing_witnesses[0].to_string(), "(false, Some(false))");
    }

    #[test]
    fn unreachable_and_redundant_arms_detected() {
        let arms = vec![
            Pattern::Ctor("Red".into(), vec![]),
            Pattern::Ctor("Red".into(), vec![]), // arm 1: duplicate -> unreachable
            Pattern::Wildcard,                   // arm 2: covers Green and Blue
            Pattern::Ctor("Blue".into(), vec![]), // arm 3: subsumed by wildcard -> unreachable
        ];

        let report = check_match_exhaustiveness(&color_type(), &arms);
        assert!(report.is_exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert_eq!(report.unreachable_arms, vec![1, 3]);
    }

    #[test]
    fn int_range_gap_witnesses_and_subsumed_arm() {
        let scrutinee = ConstructorSet::int_range(0, 10);
        let arms = vec![
            Pattern::IntRange(0, 3),
            Pattern::IntRange(1, 2), // arm 1: completely subsumed by 0..=3
            Pattern::IntRange(7, 10),
        ];

        let report = check_match_exhaustiveness(&scrutinee, &arms);
        assert!(!report.is_exhaustive);
        assert_eq!(report.unreachable_arms, vec![1]);
        assert_eq!(report.missing_witnesses, vec![Pattern::IntRange(4, 6)]);
    }
}
