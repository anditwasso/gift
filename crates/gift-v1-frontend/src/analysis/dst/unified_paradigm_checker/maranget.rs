//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeSet;

use super::model::{MatchArm, Pattern, TypeEnv, TypeSig};

// ============================================================================
// Maranget Matrix Pattern Exhaustiveness & Redundancy Checker (JFP 2007)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CtorHead {
    Unit,
    Bool(bool),
    Int(i64),
    Tuple(usize),
    EnumCtor { name: String, arity: usize },
}

impl CtorHead {
    fn arity(&self) -> usize {
        match self {
            CtorHead::Unit | CtorHead::Bool(_) | CtorHead::Int(_) => 0,
            CtorHead::Tuple(n) => *n,
            CtorHead::EnumCtor { arity, .. } => *arity,
        }
    }

    fn to_pattern(&self, args: Vec<Pattern>) -> Pattern {
        match self {
            CtorHead::Unit => Pattern::UnitLit,
            CtorHead::Bool(b) => Pattern::BoolLit(*b),
            CtorHead::Int(i) => Pattern::IntLit(*i),
            CtorHead::Tuple(_) => Pattern::Tuple(args),
            CtorHead::EnumCtor { name, .. } => Pattern::Ctor {
                name: name.clone(),
                args,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarangetReport {
    pub missing_witness: Option<Pattern>,
    pub redundant_arms: Vec<usize>,
}

/// Evaluates exhaustiveness and redundant arms for a `match` expression using Maranget's algorithm.
pub fn check_match_exhaustiveness(
    env: &TypeEnv,
    scrutinee_ty: &TypeSig,
    arms: &[MatchArm],
) -> MarangetReport {
    let mut prefix_matrix: Vec<Vec<Pattern>> = Vec::new();
    let mut redundant_arms = Vec::new();
    let col_types = [scrutinee_ty.clone()];

    for (idx, arm) in arms.iter().enumerate() {
        let row = [arm.pattern.clone()];
        if !is_useful(env, &prefix_matrix, &row, &col_types) {
            redundant_arms.push(idx);
        }
        // Guarded arms may fail at runtime and do not cover subsequent arms.
        if arm.guard.is_none() {
            prefix_matrix.push(vec![arm.pattern.clone()]);
        }
    }

    let missing_witness =
        find_missing_witness(env, &prefix_matrix, &col_types).and_then(|mut w| w.pop());

    MarangetReport {
        missing_witness,
        redundant_arms,
    }
}

fn ctor_arg_types(env: &TypeEnv, ty: &TypeSig, head: &CtorHead) -> Vec<TypeSig> {
    match (ty, head) {
        (TypeSig::Tuple(elems), CtorHead::Tuple(_)) => elems.clone(),
        (TypeSig::Enum(en), CtorHead::EnumCtor { name, .. }) => env
            .enums
            .get(en)
            .and_then(|cs| cs.iter().find(|c| c.name == *name))
            .map(|c| c.field_types.clone())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn collect_col0_ctors(matrix: &[Vec<Pattern>]) -> BTreeSet<CtorHead> {
    let mut out = BTreeSet::new();
    for row in matrix {
        if let Some(first) = row.first() {
            collect_pat_heads(first, &mut out);
        }
    }
    out
}

fn collect_pat_heads(pat: &Pattern, out: &mut BTreeSet<CtorHead>) {
    match pat {
        Pattern::Wildcard | Pattern::Var(_) => {}
        Pattern::UnitLit => {
            out.insert(CtorHead::Unit);
        }
        Pattern::BoolLit(b) => {
            out.insert(CtorHead::Bool(*b));
        }
        Pattern::IntLit(i) => {
            out.insert(CtorHead::Int(*i));
        }
        Pattern::Tuple(ps) => {
            out.insert(CtorHead::Tuple(ps.len()));
        }
        Pattern::Ctor { name, args } => {
            out.insert(CtorHead::EnumCtor {
                name: name.clone(),
                arity: args.len(),
            });
        }
        Pattern::Or(alts) => {
            for a in alts {
                collect_pat_heads(a, out);
            }
        }
    }
}

fn all_ctors_for_type(env: &TypeEnv, ty: &TypeSig) -> Option<Vec<CtorHead>> {
    match ty {
        TypeSig::Unit => Some(vec![CtorHead::Unit]),
        TypeSig::Bool => Some(vec![CtorHead::Bool(false), CtorHead::Bool(true)]),
        TypeSig::Tuple(elems) => Some(vec![CtorHead::Tuple(elems.len())]),
        TypeSig::Enum(name) => env.enums.get(name).map(|ctors| {
            ctors
                .iter()
                .map(|c| CtorHead::EnumCtor {
                    name: c.name.clone(),
                    arity: c.field_types.len(),
                })
                .collect()
        }),
        TypeSig::Never => Some(Vec::new()),
        // Infinite constructor spaces:
        TypeSig::Int
        | TypeSig::UInt
        | TypeSig::Dec
        | TypeSig::Str
        | TypeSig::Struct(_)
        | TypeSig::TypeVar(_) => None,
    }
}

fn is_complete_signature(env: &TypeEnv, ty: &TypeSig, present: &BTreeSet<CtorHead>) -> bool {
    let Some(all) = all_ctors_for_type(env, ty) else {
        return false;
    };
    all.iter().all(|c| present.contains(c))
}

fn specialize_row(row: &[Pattern], head: &CtorHead) -> Vec<Vec<Pattern>> {
    let Some((first, rest)) = row.split_first() else {
        return Vec::new();
    };
    let arity = head.arity();
    match first {
        Pattern::Wildcard | Pattern::Var(_) => {
            let mut r = vec![Pattern::Wildcard; arity];
            r.extend_from_slice(rest);
            vec![r]
        }
        Pattern::UnitLit if *head == CtorHead::Unit => vec![rest.to_vec()],
        Pattern::BoolLit(b) if *head == CtorHead::Bool(*b) => vec![rest.to_vec()],
        Pattern::IntLit(i) if *head == CtorHead::Int(*i) => vec![rest.to_vec()],
        Pattern::Tuple(ps) if *head == CtorHead::Tuple(ps.len()) => {
            let mut r = ps.clone();
            r.extend_from_slice(rest);
            vec![r]
        }
        Pattern::Ctor { name, args }
            if *head
                == CtorHead::EnumCtor {
                    name: name.clone(),
                    arity: args.len(),
                } =>
        {
            let mut r = args.clone();
            r.extend_from_slice(rest);
            vec![r]
        }
        Pattern::Or(alts) => {
            let mut out = Vec::new();
            for alt in alts {
                let mut alt_row = Vec::with_capacity(row.len());
                alt_row.push(alt.clone());
                alt_row.extend_from_slice(rest);
                out.extend(specialize_row(&alt_row, head));
            }
            out
        }
        _ => Vec::new(),
    }
}

fn specialize_matrix(matrix: &[Vec<Pattern>], head: &CtorHead) -> Vec<Vec<Pattern>> {
    matrix
        .iter()
        .flat_map(|row| specialize_row(row, head))
        .collect()
}

fn default_row(row: &[Pattern]) -> Vec<Vec<Pattern>> {
    let Some((first, rest)) = row.split_first() else {
        return Vec::new();
    };
    match first {
        Pattern::Wildcard | Pattern::Var(_) => vec![rest.to_vec()],
        Pattern::Or(alts) => {
            let mut out = Vec::new();
            for alt in alts {
                let mut alt_row = Vec::with_capacity(row.len());
                alt_row.push(alt.clone());
                alt_row.extend_from_slice(rest);
                out.extend(default_row(&alt_row));
            }
            out
        }
        _ => Vec::new(),
    }
}

fn default_matrix(matrix: &[Vec<Pattern>]) -> Vec<Vec<Pattern>> {
    matrix.iter().flat_map(|row| default_row(row)).collect()
}

/// Maranget usefulness predicate `U(matrix, row)`.
fn is_useful(
    env: &TypeEnv,
    matrix: &[Vec<Pattern>],
    row: &[Pattern],
    col_types: &[TypeSig],
) -> bool {
    if matrix.is_empty() {
        return true;
    }
    if row.is_empty() {
        return false;
    }
    let (first, rest) = (&row[0], &row[1..]);
    let head_ty = &col_types[0];
    let rest_tys = &col_types[1..];

    let head = match first {
        Pattern::Or(alts) => {
            return alts.iter().any(|alt| {
                let mut alt_row = Vec::with_capacity(row.len());
                alt_row.push(alt.clone());
                alt_row.extend_from_slice(rest);
                is_useful(env, matrix, &alt_row, col_types)
            });
        }
        Pattern::Wildcard | Pattern::Var(_) => {
            let present = collect_col0_ctors(matrix);
            return if is_complete_signature(env, head_ty, &present) {
                let all = all_ctors_for_type(env, head_ty).unwrap_or_default();
                all.iter().any(|ctor| {
                    let arg_tys = ctor_arg_types(env, head_ty, ctor);
                    let mut next_tys = arg_tys;
                    next_tys.extend_from_slice(rest_tys);
                    let mut next_row = vec![Pattern::Wildcard; ctor.arity()];
                    next_row.extend_from_slice(rest);
                    let spec = specialize_matrix(matrix, ctor);
                    is_useful(env, &spec, &next_row, &next_tys)
                })
            } else {
                let def = default_matrix(matrix);
                is_useful(env, &def, rest, rest_tys)
            };
        }
        Pattern::UnitLit => CtorHead::Unit,
        Pattern::BoolLit(b) => CtorHead::Bool(*b),
        Pattern::IntLit(i) => CtorHead::Int(*i),
        Pattern::Tuple(ps) => CtorHead::Tuple(ps.len()),
        Pattern::Ctor { name, args } => CtorHead::EnumCtor {
            name: name.clone(),
            arity: args.len(),
        },
    };
    let spec_mat = specialize_matrix(matrix, &head);
    let spec_rows = specialize_row(row, &head);
    let mut next_tys = ctor_arg_types(env, head_ty, &head);
    next_tys.extend_from_slice(rest_tys);
    spec_rows
        .iter()
        .any(|sr| is_useful(env, &spec_mat, sr, &next_tys))
}

/// Maranget witness synthesis `I(matrix, col_types)` returning a missing pattern vector if any.
fn find_missing_witness(
    env: &TypeEnv,
    matrix: &[Vec<Pattern>],
    col_types: &[TypeSig],
) -> Option<Vec<Pattern>> {
    if col_types.is_empty() {
        return if matrix.is_empty() {
            Some(Vec::new())
        } else {
            None
        };
    }
    if matrix.is_empty() {
        return Some(vec![Pattern::Wildcard; col_types.len()]);
    }

    let head_ty = &col_types[0];
    let rest_tys = &col_types[1..];
    let present = collect_col0_ctors(matrix);

    if is_complete_signature(env, head_ty, &present) {
        let all = all_ctors_for_type(env, head_ty).unwrap_or_default();
        for ctor in all {
            let arg_tys = ctor_arg_types(env, head_ty, &ctor);
            let arity = ctor.arity();
            let mut next_tys = arg_tys;
            next_tys.extend_from_slice(rest_tys);
            let spec = specialize_matrix(matrix, &ctor);
            if let Some(mut sub) = find_missing_witness(env, &spec, &next_tys) {
                let tail = sub.split_off(arity);
                let mut witness = Vec::with_capacity(1 + tail.len());
                witness.push(ctor.to_pattern(sub));
                witness.extend(tail);
                return Some(witness);
            }
        }
        None
    } else {
        let def = default_matrix(matrix);
        let rest_witness = find_missing_witness(env, &def, rest_tys)?;
        let head_witness = if present.is_empty() {
            Pattern::Wildcard
        } else if let Some(all) = all_ctors_for_type(env, head_ty) {
            match all.into_iter().find(|c| !present.contains(c)) {
                Some(missing) => {
                    let arity = missing.arity();
                    missing.to_pattern(vec![Pattern::Wildcard; arity])
                }
                None => Pattern::Wildcard,
            }
        } else {
            Pattern::Wildcard
        };
        let mut witness = Vec::with_capacity(1 + rest_witness.len());
        witness.push(head_witness);
        witness.extend(rest_witness);
        Some(witness)
    }
}
