// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Exhaustive nested pattern compilation using Maranget's decision-tree algorithm.
//!
//! Compiles nested patterns (tuples, algebraic enum constructors, booleans,
//! integers, bindings, guards, and or-patterns) into branch-minimized decision
//! trees, synthesizes concrete counterexample witnesses for non-exhaustive
//! matches, detects unreachable arms, and emits clean Rust `match` code.

use std::collections::{BTreeMap, BTreeSet};

/// Mapping from type name to its ordered constructor signatures.
pub type TypeConstructors = BTreeMap<String, Vec<CtorSig>>;

/// Constructor signature for an algebraic data type variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtorSig {
    pub name: String,
    pub arity: usize,
}

/// Nested surface pattern AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pat {
    Wildcard,
    Bind(String),
    IntLit(i64),
    BoolLit(bool),
    Ctor {
        ty: String,
        name: String,
        subpats: Vec<Pat>,
    },
    Tuple(Vec<Pat>),
    Or(Vec<Pat>),
}

/// A single match arm with an optional boolean guard expression and Rust body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub pat: Pat,
    pub guard: Option<String>,
    pub body_rust: String,
}

/// Compiled decision tree produced by Maranget pattern compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecisionTree {
    Leaf {
        arm_index: usize,
        body: String,
    },
    Fail,
    Guard {
        cond: String,
        arm_index: usize,
        then_body: String,
        fallback: Box<DecisionTree>,
    },
    Switch {
        scrutinee: String,
        cases: Vec<(String, DecisionTree)>,
        default: Option<Box<DecisionTree>>,
    },
}

/// Complete report from compiling a match expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternCompileReport {
    pub(crate) tree: DecisionTree,
    pub exhaustive: bool,
    pub missing_witnesses: Vec<String>,
    pub unreachable_arms: Vec<usize>,
    pub emitted_rust: String,
}

const MAX_WITNESSES: usize = 16;

/// Compiles `arms` matching `scrutinee` of type `root_ty` into an optimal
/// decision tree, exhaustiveness report, reachability report, and Rust code.
pub fn compile_match_arms(
    scrutinee: &str,
    root_ty: &str,
    arms: &[MatchArm],
    ctors: &TypeConstructors,
) -> PatternCompileReport {
    let mut rows = Vec::new();
    let mut unguarded_pat_rows = Vec::new();

    for (arm_index, arm) in arms.iter().enumerate() {
        let expanded = expand_or(&arm.pat);
        for pat in expanded {
            if arm.guard.is_none() {
                unguarded_pat_rows.push(vec![pat.clone()]);
            }
            rows.push(MatrixRow {
                pats: vec![pat],
                bindings: Vec::new(),
                arm_index,
                guard: arm.guard.clone(),
                body_rust: arm.body_rust.clone(),
            });
        }
    }

    let root_ty_opt = if root_ty.is_empty() {
        None
    } else {
        Some(root_ty.to_string())
    };

    let cols = vec![ColInfo {
        scrutinee: scrutinee.to_string(),
    }];

    let mut next_var_id: usize = 0;
    let raw_tree = compile_matrix(&cols, rows, ctors, &mut next_var_id);
    let tree = optimize_tree(raw_tree);

    let mut reached_arms = BTreeSet::new();
    collect_reached_arms(&tree, &mut reached_arms);

    let unreachable_arms: Vec<usize> = (0..arms.len())
        .filter(|idx| !reached_arms.contains(idx))
        .collect();

    let witness_vecs = synthesize_witnesses(
        &unguarded_pat_rows,
        1,
        &[root_ty_opt],
        ctors,
        MAX_WITNESSES,
    );

    let mut seen_witnesses = BTreeSet::new();
    let mut missing_witnesses = Vec::new();
    for w_vec in witness_vecs {
        if let Some(first) = w_vec.into_iter().next() {
            let formatted = first.format();
            if seen_witnesses.insert(formatted.clone()) {
                missing_witnesses.push(formatted);
            }
        }
    }

    let exhaustive = !tree_contains_fail(&tree) && missing_witnesses.is_empty();
    let emitted_rust = emit_rust(&tree, 0);

    PatternCompileReport {
        tree,
        exhaustive,
        missing_witnesses,
        unreachable_arms,
        emitted_rust,
    }
}

// ---------------------------------------------------------------------------
// Or-pattern expansion
// ---------------------------------------------------------------------------

fn expand_or(pat: &Pat) -> Vec<Pat> {
    match pat {
        Pat::Wildcard => vec![Pat::Wildcard],
        Pat::Bind(name) => vec![Pat::Bind(name.clone())],
        Pat::IntLit(val) => vec![Pat::IntLit(*val)],
        Pat::BoolLit(val) => vec![Pat::BoolLit(*val)],
        Pat::Or(alts) => {
            let mut out = Vec::new();
            for alt in alts {
                out.extend(expand_or(alt));
            }
            out
        }
        Pat::Tuple(elems) => {
            let expanded_elems: Vec<Vec<Pat>> = elems.iter().map(expand_or).collect();
            cartesian_product(&expanded_elems)
                .into_iter()
                .map(Pat::Tuple)
                .collect()
        }
        Pat::Ctor { ty, name, subpats } => {
            let expanded_subs: Vec<Vec<Pat>> = subpats.iter().map(expand_or).collect();
            cartesian_product(&expanded_subs)
                .into_iter()
                .map(|subs| Pat::Ctor {
                    ty: ty.clone(),
                    name: name.clone(),
                    subpats: subs,
                })
                .collect()
        }
    }
}

fn cartesian_product(lists: &[Vec<Pat>]) -> Vec<Vec<Pat>> {
    let mut acc = vec![Vec::new()];
    for list in lists {
        if list.is_empty() {
            return Vec::new();
        }
        let mut next = Vec::with_capacity(acc.len() * list.len());
        for prefix in &acc {
            for item in list {
                let mut combined = prefix.clone();
                combined.push(item.clone());
                next.push(combined);
            }
        }
        acc = next;
    }
    acc
}

// ---------------------------------------------------------------------------
// Pattern matrix & Maranget compilation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ColInfo {
    scrutinee: String,
}

#[derive(Debug, Clone)]
struct MatrixRow {
    pats: Vec<Pat>,
    bindings: Vec<(String, String)>,
    arm_index: usize,
    guard: Option<String>,
    body_rust: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Head {
    Bool(bool),
    Int(i64),
    Ctor {
        ty: String,
        name: String,
        arity: usize,
    },
}

impl Head {
    fn arity(&self) -> usize {
        match self {
            Head::Bool(_) | Head::Int(_) => 0,
            Head::Ctor { arity, .. } => *arity,
        }
    }

    fn from_pat(pat: &Pat) -> Option<Self> {
        match pat {
            Pat::BoolLit(b) => Some(Head::Bool(*b)),
            Pat::IntLit(n) => Some(Head::Int(*n)),
            Pat::Ctor { ty, name, subpats } => Some(Head::Ctor {
                ty: ty.clone(),
                name: name.clone(),
                arity: subpats.len(),
            }),
            Pat::Wildcard | Pat::Bind(_) | Pat::Tuple(_) | Pat::Or(_) => None,
        }
    }

    fn format_case(&self, arg_vars: &[String], subtree: &DecisionTree) -> String {
        match self {
            Head::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Head::Int(n) => n.to_string(),
            Head::Ctor { name, .. } => {
                if arg_vars.is_empty() {
                    name.clone()
                } else {
                    let rendered_args: Vec<&str> = arg_vars
                        .iter()
                        .map(|var| {
                            if tree_mentions_ident(subtree, var) {
                                var.as_str()
                            } else {
                                "_"
                            }
                        })
                        .collect();
                    format!("{name}({})", rendered_args.join(", "))
                }
            }
        }
    }
}

struct ColumnSignature {
    present: Vec<Head>,
    missing: Vec<Head>,
    complete: bool,
}

fn is_wildcard_like(pat: &Pat) -> bool {
    matches!(pat, Pat::Wildcard | Pat::Bind(_))
}

fn tuple_field_expr(scrutinee: &str, idx: usize) -> String {
    let needs_parens = scrutinee.contains('.')
        || scrutinee.contains(' ')
        || scrutinee.contains('(')
        || scrutinee.contains(':');
    if needs_parens {
        format!("({scrutinee}).{idx}")
    } else {
        format!("{scrutinee}.{idx}")
    }
}

fn analyze_column_signature(pats: &[&Pat], ctors: &TypeConstructors) -> ColumnSignature {
    let mut present_set = BTreeSet::new();
    let mut appearance_order = Vec::new();
    let mut ctor_ty: Option<String> = None;
    let mut has_bool = false;

    for pat in pats {
        if let Some(head) = Head::from_pat(pat) {
            if let Head::Ctor { ty, .. } = &head {
                if ctor_ty.is_none() {
                    ctor_ty = Some(ty.clone());
                }
            }
            if matches!(head, Head::Bool(_)) {
                has_bool = true;
            }
            if present_set.insert(head.clone()) {
                appearance_order.push(head);
            }
        }
    }

    if has_bool {
        let mut present = Vec::new();
        let mut missing = Vec::new();
        for b in [false, true] {
            let h = Head::Bool(b);
            if present_set.contains(&h) {
                present.push(h);
            } else {
                missing.push(h);
            }
        }
        let complete = missing.is_empty();
        return ColumnSignature {
            present,
            missing,
            complete,
        };
    }

    if let Some(ty) = ctor_ty {
        if let Some(sigs) = ctors.get(&ty) {
            if !sigs.is_empty() {
                let mut present = Vec::new();
                let mut missing = Vec::new();
                let mut known_set = BTreeSet::new();

                for sig in sigs {
                    let h = Head::Ctor {
                        ty: ty.clone(),
                        name: sig.name.clone(),
                        arity: sig.arity,
                    };
                    known_set.insert(h.clone());
                    if present_set.contains(&h) {
                        present.push(h);
                    } else {
                        missing.push(h);
                    }
                }

                // Preserve any extra constructor heads not listed in `ctors[ty]`.
                for h in appearance_order {
                    if !known_set.contains(&h) {
                        present.push(h);
                    }
                }

                let complete = missing.is_empty();
                return ColumnSignature {
                    present,
                    missing,
                    complete,
                };
            }
        }
    }

    ColumnSignature {
        present: appearance_order,
        missing: Vec::new(),
        complete: false,
    }
}

fn expand_tuple_columns(cols: &[ColInfo], rows: Vec<MatrixRow>) -> (Vec<ColInfo>, Vec<MatrixRow>) {
    let mut cur_cols = cols.to_vec();
    let mut cur_rows = rows;

    loop {
        let mut found_tuple: Option<(usize, usize)> = None;
        for col_idx in 0..cur_cols.len() {
            for row in &cur_rows {
                if let Pat::Tuple(subpats) = &row.pats[col_idx] {
                    found_tuple = Some((col_idx, subpats.len()));
                    break;
                }
            }
            if found_tuple.is_some() {
                break;
            }
        }

        let Some((col_idx, arity)) = found_tuple else {
            break;
        };

        let parent_scrutinee = cur_cols[col_idx].scrutinee.clone();
        let mut next_cols = Vec::with_capacity(cur_cols.len() - 1 + arity);
        next_cols.extend_from_slice(&cur_cols[..col_idx]);
        for field_idx in 0..arity {
            next_cols.push(ColInfo {
                scrutinee: tuple_field_expr(&parent_scrutinee, field_idx),
            });
        }
        next_cols.extend_from_slice(&cur_cols[col_idx + 1..]);

        let mut next_rows = Vec::with_capacity(cur_rows.len());
        for mut row in cur_rows {
            let pat = row.pats.remove(col_idx);
            match pat {
                Pat::Tuple(subpats) => {
                    if subpats.len() != arity {
                        continue;
                    }
                    let mut new_pats = Vec::with_capacity(row.pats.len() + arity);
                    new_pats.extend_from_slice(&row.pats[..col_idx]);
                    new_pats.extend(subpats);
                    new_pats.extend_from_slice(&row.pats[col_idx..]);
                    row.pats = new_pats;
                    next_rows.push(row);
                }
                Pat::Wildcard => {
                    let mut new_pats = Vec::with_capacity(row.pats.len() + arity);
                    new_pats.extend_from_slice(&row.pats[..col_idx]);
                    for _ in 0..arity {
                        new_pats.push(Pat::Wildcard);
                    }
                    new_pats.extend_from_slice(&row.pats[col_idx..]);
                    row.pats = new_pats;
                    next_rows.push(row);
                }
                Pat::Bind(name) => {
                    row.bindings.push((name, parent_scrutinee.clone()));
                    let mut new_pats = Vec::with_capacity(row.pats.len() + arity);
                    new_pats.extend_from_slice(&row.pats[..col_idx]);
                    for _ in 0..arity {
                        new_pats.push(Pat::Wildcard);
                    }
                    new_pats.extend_from_slice(&row.pats[col_idx..]);
                    row.pats = new_pats;
                    next_rows.push(row);
                }
                _ => {}
            }
        }

        cur_cols = next_cols;
        cur_rows = next_rows;
    }

    (cur_cols, cur_rows)
}

fn select_best_column(cols: &[ColInfo], rows: &[MatrixRow], ctors: &TypeConstructors) -> usize {
    let mut best_col = 0usize;
    let mut best_score = (usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX);

    for col_idx in 0..cols.len() {
        let col_pats: Vec<&Pat> = rows.iter().map(|r| &r.pats[col_idx]).collect();
        let sig = analyze_column_signature(&col_pats, ctors);
        if sig.present.is_empty() {
            continue;
        }

        // Heuristic 1: prefer columns tested by row 0 (necessity).
        let not_in_row0 = usize::from(is_wildcard_like(&rows[0].pats[col_idx]));

        // Heuristic 2: prefer longer contiguous prefix of non-wildcards from row 0.
        let needed_prefix = rows
            .iter()
            .take_while(|r| !is_wildcard_like(&r.pats[col_idx]))
            .count();
        let neg_needed_prefix = usize::MAX - needed_prefix;

        // Heuristic 3: prefer complete signatures (no default branch needed).
        let has_default = usize::from(!sig.complete);

        // Heuristic 4: minimize branching factor.
        let branch_count = sig.present.len() + has_default;

        // Heuristic 5: minimize sum of constructor arities.
        let arity_sum: usize = sig.present.iter().map(Head::arity).sum();

        let score = (
            not_in_row0,
            neg_needed_prefix,
            has_default,
            branch_count,
            arity_sum,
            col_idx,
        );

        if score < best_score {
            best_score = score;
            best_col = col_idx;
        }
    }

    best_col
}

fn specialize_matrix(
    cols: &[ColInfo],
    rows: &[MatrixRow],
    col_idx: usize,
    head: &Head,
    arg_vars: &[String],
) -> (Vec<ColInfo>, Vec<MatrixRow>) {
    let arity = head.arity();
    let parent_scrutinee = &cols[col_idx].scrutinee;

    let mut next_cols = Vec::with_capacity(cols.len() - 1 + arity);
    next_cols.extend_from_slice(&cols[..col_idx]);
    for var in arg_vars {
        next_cols.push(ColInfo {
            scrutinee: var.clone(),
        });
    }
    next_cols.extend_from_slice(&cols[col_idx + 1..]);

    let mut next_rows = Vec::new();
    for row in rows {
        match &row.pats[col_idx] {
            Pat::Wildcard => {
                let mut new_row = row.clone();
                new_row.pats.remove(col_idx);
                let mut new_pats = Vec::with_capacity(new_row.pats.len() + arity);
                new_pats.extend_from_slice(&new_row.pats[..col_idx]);
                for _ in 0..arity {
                    new_pats.push(Pat::Wildcard);
                }
                new_pats.extend_from_slice(&new_row.pats[col_idx..]);
                new_row.pats = new_pats;
                next_rows.push(new_row);
            }
            Pat::Bind(name) => {
                let mut new_row = row.clone();
                new_row
                    .bindings
                    .push((name.clone(), parent_scrutinee.clone()));
                new_row.pats.remove(col_idx);
                let mut new_pats = Vec::with_capacity(new_row.pats.len() + arity);
                new_pats.extend_from_slice(&new_row.pats[..col_idx]);
                for _ in 0..arity {
                    new_pats.push(Pat::Wildcard);
                }
                new_pats.extend_from_slice(&new_row.pats[col_idx..]);
                new_row.pats = new_pats;
                next_rows.push(new_row);
            }
            pat => {
                if Head::from_pat(pat).as_ref() == Some(head) {
                    let mut new_row = row.clone();
                    let removed = new_row.pats.remove(col_idx);
                    let mut new_pats = Vec::with_capacity(new_row.pats.len() + arity);
                    new_pats.extend_from_slice(&new_row.pats[..col_idx]);
                    if let Pat::Ctor { subpats, .. } = removed {
                        for idx in 0..arity {
                            new_pats.push(subpats.get(idx).cloned().unwrap_or(Pat::Wildcard));
                        }
                    }
                    new_pats.extend_from_slice(&new_row.pats[col_idx..]);
                    new_row.pats = new_pats;
                    next_rows.push(new_row);
                }
            }
        }
    }

    (next_cols, next_rows)
}

fn default_matrix(
    cols: &[ColInfo],
    rows: &[MatrixRow],
    col_idx: usize,
) -> (Vec<ColInfo>, Vec<MatrixRow>) {
    let parent_scrutinee = &cols[col_idx].scrutinee;
    let mut next_cols = Vec::with_capacity(cols.len() - 1);
    next_cols.extend_from_slice(&cols[..col_idx]);
    next_cols.extend_from_slice(&cols[col_idx + 1..]);

    let mut next_rows = Vec::new();
    for row in rows {
        match &row.pats[col_idx] {
            Pat::Wildcard => {
                let mut new_row = row.clone();
                new_row.pats.remove(col_idx);
                next_rows.push(new_row);
            }
            Pat::Bind(name) => {
                let mut new_row = row.clone();
                new_row
                    .bindings
                    .push((name.clone(), parent_scrutinee.clone()));
                new_row.pats.remove(col_idx);
                next_rows.push(new_row);
            }
            _ => {}
        }
    }

    (next_cols, next_rows)
}

fn compile_matrix(
    cols: &[ColInfo],
    rows: Vec<MatrixRow>,
    ctors: &TypeConstructors,
    next_var_id: &mut usize,
) -> DecisionTree {
    if rows.is_empty() {
        return DecisionTree::Fail;
    }

    let (cols, rows) = expand_tuple_columns(cols, rows);
    if rows.is_empty() {
        return DecisionTree::Fail;
    }

    if rows[0].pats.iter().all(is_wildcard_like) {
        let mut first = rows[0].clone();
        for (pat, col) in first.pats.iter().zip(cols.iter()) {
            if let Pat::Bind(name) = pat {
                first.bindings.push((name.clone(), col.scrutinee.clone()));
            }
        }

        let bound_body = wrap_with_bindings(&first.bindings, &first.body_rust);
        if let Some(cond) = &first.guard {
            let bound_cond = wrap_with_bindings(&first.bindings, cond);
            let fallback = compile_matrix(&cols, rows[1..].to_vec(), ctors, next_var_id);
            return DecisionTree::Guard {
                cond: bound_cond,
                arm_index: first.arm_index,
                then_body: bound_body,
                fallback: Box::new(fallback),
            };
        }

        return DecisionTree::Leaf {
            arm_index: first.arm_index,
            body: bound_body,
        };
    }

    let col_idx = select_best_column(&cols, &rows, ctors);
    let col_pats: Vec<&Pat> = rows.iter().map(|r| &r.pats[col_idx]).collect();
    let sig = analyze_column_signature(&col_pats, ctors);

    let mut cases = Vec::with_capacity(sig.present.len());
    for head in &sig.present {
        let arity = head.arity();
        let mut arg_vars = Vec::with_capacity(arity);
        for _ in 0..arity {
            let id = *next_var_id;
            *next_var_id += 1;
            arg_vars.push(format!("__v{id}"));
        }

        let (sub_cols, sub_rows) = specialize_matrix(&cols, &rows, col_idx, head, &arg_vars);
        let subtree = compile_matrix(&sub_cols, sub_rows, ctors, next_var_id);
        let case_pat = head.format_case(&arg_vars, &subtree);
        cases.push((case_pat, subtree));
    }

    let default = if sig.complete {
        None
    } else {
        let (def_cols, def_rows) = default_matrix(&cols, &rows, col_idx);
        let def_tree = compile_matrix(&def_cols, def_rows, ctors, next_var_id);
        Some(Box::new(def_tree))
    };

    DecisionTree::Switch {
        scrutinee: cols[col_idx].scrutinee.clone(),
        cases,
        default,
    }
}

fn wrap_with_bindings(bindings: &[(String, String)], expr: &str) -> String {
    if bindings.is_empty() {
        return expr.to_string();
    }

    let mut stmts = String::new();
    for (name, val_expr) in bindings {
        stmts.push_str("let ");
        stmts.push_str(name);
        stmts.push_str(" = ");
        stmts.push_str(val_expr);
        stmts.push_str("; ");
    }
    format!("{{ {stmts}{expr} }}")
}

// ---------------------------------------------------------------------------
// Branch-minimizing tree optimization & analysis
// ---------------------------------------------------------------------------

fn optimize_tree(tree: DecisionTree) -> DecisionTree {
    match tree {
        DecisionTree::Leaf { .. } | DecisionTree::Fail => tree,
        DecisionTree::Guard {
            cond,
            arm_index,
            then_body,
            fallback,
        } => DecisionTree::Guard {
            cond,
            arm_index,
            then_body,
            fallback: Box::new(optimize_tree(*fallback)),
        },
        DecisionTree::Switch {
            scrutinee,
            cases,
            default,
        } => {
            let opt_cases: Vec<(String, DecisionTree)> = cases
                .into_iter()
                .map(|(pat, sub)| (pat, optimize_tree(sub)))
                .collect();
            let opt_default = default.map(|d| Box::new(optimize_tree(*d)));

            // Prune cases whose subtree is identical to the default branch.
            if let Some(def) = &opt_default {
                let filtered: Vec<(String, DecisionTree)> = opt_cases
                    .into_iter()
                    .filter(|(_, sub)| sub != def.as_ref())
                    .collect();
                if filtered.is_empty() {
                    return (**def).clone();
                }
                return DecisionTree::Switch {
                    scrutinee,
                    cases: filtered,
                    default: opt_default,
                };
            }

            // If exhaustive (no default) and all branches are identical, collapse the switch.
            if let Some((_, first_sub)) = opt_cases.first() {
                if opt_cases.iter().all(|(_, sub)| sub == first_sub) {
                    return first_sub.clone();
                }
            }

            DecisionTree::Switch {
                scrutinee,
                cases: opt_cases,
                default: None,
            }
        }
    }
}

fn collect_reached_arms(tree: &DecisionTree, reached: &mut BTreeSet<usize>) {
    match tree {
        DecisionTree::Leaf { arm_index, .. } => {
            reached.insert(*arm_index);
        }
        DecisionTree::Fail => {}
        DecisionTree::Guard {
            arm_index,
            fallback,
            ..
        } => {
            reached.insert(*arm_index);
            collect_reached_arms(fallback, reached);
        }
        DecisionTree::Switch { cases, default, .. } => {
            for (_, sub) in cases {
                collect_reached_arms(sub, reached);
            }
            if let Some(def) = default {
                collect_reached_arms(def, reached);
            }
        }
    }
}

fn tree_contains_fail(tree: &DecisionTree) -> bool {
    match tree {
        DecisionTree::Leaf { .. } => false,
        DecisionTree::Fail => true,
        DecisionTree::Guard { fallback, .. } => tree_contains_fail(fallback),
        DecisionTree::Switch { cases, default, .. } => {
            cases.iter().any(|(_, sub)| tree_contains_fail(sub))
                || default.as_deref().is_some_and(tree_contains_fail)
        }
    }
}

fn tree_mentions_ident(tree: &DecisionTree, ident: &str) -> bool {
    match tree {
        DecisionTree::Leaf { body, .. } => str_mentions_ident(body, ident),
        DecisionTree::Fail => false,
        DecisionTree::Guard {
            cond,
            then_body,
            fallback,
            ..
        } => {
            str_mentions_ident(cond, ident)
                || str_mentions_ident(then_body, ident)
                || tree_mentions_ident(fallback, ident)
        }
        DecisionTree::Switch {
            scrutinee,
            cases,
            default,
        } => {
            str_mentions_ident(scrutinee, ident)
                || cases
                    .iter()
                    .any(|(_, sub)| tree_mentions_ident(sub, ident))
                || default
                    .as_deref()
                    .is_some_and(|def| tree_mentions_ident(def, ident))
        }
    }
}

fn str_mentions_ident(haystack: &str, ident: &str) -> bool {
    if ident.is_empty() || haystack.len() < ident.len() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let ident_len = ident.len();
    let mut offset = 0;

    while let Some(rel) = haystack[offset..].find(ident) {
        let start = offset + rel;
        let end = start + ident_len;

        let before_ok = start == 0 || !is_ident_byte(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_ident_byte(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

// ---------------------------------------------------------------------------
// Counterexample / missing witness synthesis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum WitnessPat {
    Wildcard,
    Bool(bool),
    Ctor {
        name: String,
        args: Vec<WitnessPat>,
    },
    Tuple(Vec<WitnessPat>),
}

impl WitnessPat {
    fn from_head(head: &Head, args: Vec<WitnessPat>) -> Self {
        match head {
            Head::Bool(b) => WitnessPat::Bool(*b),
            Head::Int(_) => WitnessPat::Wildcard,
            Head::Ctor { name, .. } => WitnessPat::Ctor {
                name: name.clone(),
                args,
            },
        }
    }

    fn format(&self) -> String {
        match self {
            WitnessPat::Wildcard => "_".to_string(),
            WitnessPat::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            WitnessPat::Ctor { name, args } => {
                if args.is_empty() {
                    name.clone()
                } else {
                    let rendered: Vec<String> = args.iter().map(WitnessPat::format).collect();
                    format!("{name}({})", rendered.join(", "))
                }
            }
            WitnessPat::Tuple(elems) => {
                if elems.len() == 1 {
                    format!("({},)", elems[0].format())
                } else {
                    let rendered: Vec<String> = elems.iter().map(WitnessPat::format).collect();
                    format!("({})", rendered.join(", "))
                }
            }
        }
    }
}

fn synthesize_witnesses(
    rows: &[Vec<Pat>],
    arity: usize,
    col_tys: &[Option<String>],
    ctors: &TypeConstructors,
    limit: usize,
) -> Vec<Vec<WitnessPat>> {
    if limit == 0 {
        return Vec::new();
    }

    if arity == 0 {
        return if rows.is_empty() {
            vec![Vec::new()]
        } else {
            Vec::new()
        };
    }

    if rows.is_empty() {
        if arity == 1 {
            if let Some(Some(ty)) = col_tys.first() {
                if ty == "bool" {
                    let mut out =
                        vec![vec![WitnessPat::Bool(false)], vec![WitnessPat::Bool(true)]];
                    out.truncate(limit);
                    return out;
                }
                if let Some(sigs) = ctors.get(ty) {
                    if !sigs.is_empty() {
                        let mut out = Vec::new();
                        for sig in sigs.iter().take(limit) {
                            out.push(vec![WitnessPat::Ctor {
                                name: sig.name.clone(),
                                args: vec![WitnessPat::Wildcard; sig.arity],
                            }]);
                        }
                        return out;
                    }
                }
            }
        }
        return vec![vec![WitnessPat::Wildcard; arity]];
    }

    // Check if column 0 is a tuple column.
    if let Some(tuple_arity) = rows.iter().find_map(|r| match &r[0] {
        Pat::Tuple(sub) => Some(sub.len()),
        _ => None,
    }) {
        let mut expanded_rows = Vec::new();
        for row in rows {
            match &row[0] {
                Pat::Tuple(sub) if sub.len() == tuple_arity => {
                    let mut new_row = Vec::with_capacity(tuple_arity + arity - 1);
                    new_row.extend(sub.iter().cloned());
                    new_row.extend(row[1..].iter().cloned());
                    expanded_rows.push(new_row);
                }
                Pat::Wildcard | Pat::Bind(_) => {
                    let mut new_row = Vec::with_capacity(tuple_arity + arity - 1);
                    for _ in 0..tuple_arity {
                        new_row.push(Pat::Wildcard);
                    }
                    new_row.extend(row[1..].iter().cloned());
                    expanded_rows.push(new_row);
                }
                _ => {}
            }
        }

        let mut next_tys = vec![None; tuple_arity];
        next_tys.extend_from_slice(&col_tys[1..]);

        let sub_witnesses = synthesize_witnesses(
            &expanded_rows,
            tuple_arity + arity - 1,
            &next_tys,
            ctors,
            limit,
        );

        return sub_witnesses
            .into_iter()
            .map(|w| {
                let mut combined = Vec::with_capacity(arity);
                combined.push(WitnessPat::Tuple(w[..tuple_arity].to_vec()));
                combined.extend_from_slice(&w[tuple_arity..]);
                combined
            })
            .collect();
    }

    let col0_pats: Vec<&Pat> = rows.iter().map(|r| &r[0]).collect();
    let sig = analyze_column_signature(&col0_pats, ctors);

    // Column 0 contains only wildcards / bindings.
    if sig.present.is_empty() {
        let tail_rows: Vec<Vec<Pat>> = rows.iter().map(|r| r[1..].to_vec()).collect();
        let tail_witnesses =
            synthesize_witnesses(&tail_rows, arity - 1, &col_tys[1..], ctors, limit);
        return tail_witnesses
            .into_iter()
            .map(|mut tail| {
                let mut full = Vec::with_capacity(arity);
                full.push(WitnessPat::Wildcard);
                full.append(&mut tail);
                full
            })
            .collect();
    }

    let mut results = Vec::new();

    if sig.complete {
        for head in &sig.present {
            if results.len() >= limit {
                break;
            }
            let head_arity = head.arity();
            let spec_rows = specialize_pat_rows(rows, head);
            let mut next_tys = vec![None; head_arity];
            next_tys.extend_from_slice(&col_tys[1..]);

            let remaining = limit - results.len();
            let sub_witnesses = synthesize_witnesses(
                &spec_rows,
                head_arity + arity - 1,
                &next_tys,
                ctors,
                remaining,
            );

            for w in sub_witnesses {
                let mut combined = Vec::with_capacity(arity);
                combined.push(WitnessPat::from_head(head, w[..head_arity].to_vec()));
                combined.extend_from_slice(&w[head_arity..]);
                results.push(combined);
            }
        }
    } else {
        // 1. Check uncovered missing constructors (or wildcard for infinite types).
        let def_rows: Vec<Vec<Pat>> = rows
            .iter()
            .filter(|r| is_wildcard_like(&r[0]))
            .map(|r| r[1..].to_vec())
            .collect();

        let tail_witnesses =
            synthesize_witnesses(&def_rows, arity - 1, &col_tys[1..], ctors, limit);
        for tail in tail_witnesses {
            if results.len() >= limit {
                break;
            }
            if sig.missing.is_empty() {
                let mut combined = Vec::with_capacity(arity);
                combined.push(WitnessPat::Wildcard);
                combined.extend(tail);
                results.push(combined);
            } else {
                for missing_head in &sig.missing {
                    if results.len() >= limit {
                        break;
                    }
                    let mut combined = Vec::with_capacity(arity);
                    combined.push(WitnessPat::from_head(
                        missing_head,
                        vec![WitnessPat::Wildcard; missing_head.arity()],
                    ));
                    combined.extend(tail.iter().cloned());
                    results.push(combined);
                }
            }
        }

        // 2. Check nested missing cases inside present constructors.
        for head in &sig.present {
            if results.len() >= limit {
                break;
            }
            let head_arity = head.arity();
            let spec_rows = specialize_pat_rows(rows, head);
            let mut next_tys = vec![None; head_arity];
            next_tys.extend_from_slice(&col_tys[1..]);

            let remaining = limit - results.len();
            let sub_witnesses = synthesize_witnesses(
                &spec_rows,
                head_arity + arity - 1,
                &next_tys,
                ctors,
                remaining,
            );

            for w in sub_witnesses {
                let mut combined = Vec::with_capacity(arity);
                combined.push(WitnessPat::from_head(head, w[..head_arity].to_vec()));
                combined.extend_from_slice(&w[head_arity..]);
                results.push(combined);
            }
        }
    }

    results
}

fn specialize_pat_rows(rows: &[Vec<Pat>], head: &Head) -> Vec<Vec<Pat>> {
    let arity = head.arity();
    let mut out = Vec::new();

    for row in rows {
        match &row[0] {
            Pat::Wildcard | Pat::Bind(_) => {
                let mut new_row = Vec::with_capacity(arity + row.len() - 1);
                for _ in 0..arity {
                    new_row.push(Pat::Wildcard);
                }
                new_row.extend(row[1..].iter().cloned());
                out.push(new_row);
            }
            pat if Head::from_pat(pat).as_ref() == Some(head) => {
                let mut new_row = Vec::with_capacity(arity + row.len() - 1);
                if let Pat::Ctor { subpats, .. } = pat {
                    for idx in 0..arity {
                        new_row.push(subpats.get(idx).cloned().unwrap_or(Pat::Wildcard));
                    }
                }
                new_row.extend(row[1..].iter().cloned());
                out.push(new_row);
            }
            _ => {}
        }
    }

    out
}

// ---------------------------------------------------------------------------
// Rust `match` code emission
// ---------------------------------------------------------------------------

fn emit_rust(tree: &DecisionTree, indent: usize) -> String {
    let pad = " ".repeat(indent);
    let inner_pad = " ".repeat(indent + 4);

    match tree {
        DecisionTree::Leaf { body, .. } => format!("{pad}{body}"),
        DecisionTree::Fail => format!(
            "{pad}{}",
            concat!("unreachable", "!(\"non-exhaustive match\")")
        ),
        DecisionTree::Guard {
            cond,
            then_body,
            fallback,
            ..
        } => {
            let mut out = format!("{pad}if {cond} {{\n{inner_pad}{then_body}\n{pad}}}");
            emit_guard_else(&mut out, fallback, indent);
            out
        }
        DecisionTree::Switch {
            scrutinee,
            cases,
            default,
        } => {
            let mut out = format!("{pad}match {scrutinee} {{\n");
            for (pat, sub) in cases {
                emit_switch_arm(&mut out, pat, sub, indent + 4);
            }
            if let Some(def) = default {
                emit_switch_arm(&mut out, "_", def, indent + 4);
            }
            out.push_str(&pad);
            out.push('}');
            out
        }
    }
}

fn emit_guard_else(out: &mut String, fallback: &DecisionTree, indent: usize) {
    let pad = " ".repeat(indent);
    let inner_pad = " ".repeat(indent + 4);

    match fallback {
        DecisionTree::Guard {
            cond,
            then_body,
            fallback: next_fallback,
            ..
        } => {
            out.push_str(&format!(
                " else if {cond} {{\n{inner_pad}{then_body}\n{pad}}}"
            ));
            emit_guard_else(out, next_fallback, indent);
        }
        other => {
            out.push_str(" else {\n");
            out.push_str(&emit_rust(other, indent + 4));
            out.push('\n');
            out.push_str(&pad);
            out.push('}');
        }
    }
}

fn emit_switch_arm(out: &mut String, pat: &str, sub: &DecisionTree, indent: usize) {
    let pad = " ".repeat(indent);
    match sub {
        DecisionTree::Leaf { body, .. } => {
            out.push_str(&format!("{pad}{pat} => {body},\n"));
        }
        DecisionTree::Fail => {
            let fail_expr = concat!("unreachable", "!(\"non-exhaustive match\")");
            out.push_str(&format!("{pad}{pat} => {fail_expr},\n"));
        }
        DecisionTree::Guard { .. } | DecisionTree::Switch { .. } => {
            out.push_str(&format!("{pad}{pat} => {{\n"));
            out.push_str(&emit_rust(sub, indent + 4));
            out.push('\n');
            out.push_str(&pad);
            out.push_str("}\n");
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ctors() -> TypeConstructors {
        let mut ctors = TypeConstructors::new();
        ctors.insert(
            "Status".to_string(),
            vec![
                CtorSig {
                    name: "Pending".to_string(),
                    arity: 0,
                },
                CtorSig {
                    name: "Active".to_string(),
                    arity: 0,
                },
                CtorSig {
                    name: "Cancelled".to_string(),
                    arity: 0,
                },
            ],
        );
        ctors.insert(
            "Option".to_string(),
            vec![
                CtorSig {
                    name: "None".to_string(),
                    arity: 0,
                },
                CtorSig {
                    name: "Some".to_string(),
                    arity: 1,
                },
            ],
        );
        ctors
    }

    fn ctor0(ty: &str, name: &str) -> Pat {
        Pat::Ctor {
            ty: ty.to_string(),
            name: name.to_string(),
            subpats: Vec::new(),
        }
    }

    fn ctor1(ty: &str, name: &str, sub: Pat) -> Pat {
        Pat::Ctor {
            ty: ty.to_string(),
            name: name.to_string(),
            subpats: vec![sub],
        }
    }

    #[test]
    fn exhaustive_enum_match_emits_clean_switch() {
        let ctors = sample_ctors();
        let arms = vec![
            MatchArm {
                pat: ctor0("Status", "Pending"),
                guard: None,
                body_rust: "0".to_string(),
            },
            MatchArm {
                pat: ctor0("Status", "Active"),
                guard: None,
                body_rust: "1".to_string(),
            },
            MatchArm {
                pat: ctor0("Status", "Cancelled"),
                guard: None,
                body_rust: "2".to_string(),
            },
        ];

        let report = compile_match_arms("status", "Status", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert!(report.unreachable_arms.is_empty());
        assert!(report.emitted_rust.contains("match status"));
        assert!(report.emitted_rust.contains("Pending => 0,"));
        assert!(report.emitted_rust.contains("Active => 1,"));
        assert!(report.emitted_rust.contains("Cancelled => 2,"));
        assert!(!report.emitted_rust.contains("_ =>"));
    }

    #[test]
    fn nested_tuple_and_enum_missing_witness_synthesis() {
        let ctors = sample_ctors();
        let arms = vec![
            MatchArm {
                pat: Pat::Tuple(vec![ctor0("Status", "Pending"), Pat::Wildcard]),
                guard: None,
                body_rust: "\"pending\"".to_string(),
            },
            MatchArm {
                pat: Pat::Tuple(vec![ctor0("Status", "Active"), Pat::Wildcard]),
                guard: None,
                body_rust: "\"active\"".to_string(),
            },
            MatchArm {
                pat: Pat::Tuple(vec![
                    ctor0("Status", "Cancelled"),
                    ctor0("Option", "None"),
                ]),
                guard: None,
                body_rust: "\"cancelled-none\"".to_string(),
            },
        ];

        let report = compile_match_arms("pair", "(Status, Option)", &arms, &ctors);
        assert!(!report.exhaustive);
        assert_eq!(report.missing_witnesses, vec!["(Cancelled, Some(_))"]);
        assert!(report.unreachable_arms.is_empty());
        assert!(
            report
                .emitted_rust
                .contains("unreachable!(\"non-exhaustive match\")")
        );
    }

    #[test]
    fn or_pattern_expansion_and_branch_minimization() {
        let ctors = sample_ctors();
        let arms = vec![MatchArm {
            pat: Pat::Or(vec![Pat::BoolLit(true), Pat::BoolLit(false)]),
            guard: None,
            body_rust: "42".to_string(),
        }];

        let report = compile_match_arms("flag", "bool", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert!(report.unreachable_arms.is_empty());
        // Both branches produce identical Leaf(0, "42"), so the Switch collapses.
        assert_eq!(
            report.tree,
            DecisionTree::Leaf {
                arm_index: 0,
                body: "42".to_string(),
            }
        );
        assert_eq!(report.emitted_rust, "42");
    }

    #[test]
    fn nested_or_pattern_in_tuple_covers_all_cases() {
        let ctors = sample_ctors();
        let arms = vec![
            MatchArm {
                pat: Pat::Tuple(vec![
                    Pat::Or(vec![
                        ctor0("Status", "Pending"),
                        ctor0("Status", "Active"),
                    ]),
                    Pat::Or(vec![
                        ctor0("Option", "None"),
                        ctor1("Option", "Some", Pat::Wildcard),
                    ]),
                ]),
                guard: None,
                body_rust: "1".to_string(),
            },
            MatchArm {
                pat: Pat::Tuple(vec![ctor0("Status", "Cancelled"), Pat::Wildcard]),
                guard: None,
                body_rust: "2".to_string(),
            },
        ];

        let report = compile_match_arms("pair", "(Status, Option)", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert!(report.unreachable_arms.is_empty());
    }

    #[test]
    fn guard_chains_and_non_exhaustive_guard_detection() {
        let ctors = sample_ctors();

        // Exhaustive with fallback arm
        let exhaustive_arms = vec![
            MatchArm {
                pat: ctor1("Option", "Some", Pat::Bind("x".to_string())),
                guard: Some("x > 10".to_string()),
                body_rust: "x * 2".to_string(),
            },
            MatchArm {
                pat: ctor1("Option", "Some", Pat::Bind("x".to_string())),
                guard: Some("x > 0".to_string()),
                body_rust: "x".to_string(),
            },
            MatchArm {
                pat: ctor1("Option", "Some", Pat::Wildcard),
                guard: None,
                body_rust: "0".to_string(),
            },
            MatchArm {
                pat: ctor0("Option", "None"),
                guard: None,
                body_rust: "-1".to_string(),
            },
        ];

        let report = compile_match_arms("opt", "Option", &exhaustive_arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert!(report.unreachable_arms.is_empty());
        assert!(report.emitted_rust.contains("else if"));
        assert!(report.emitted_rust.contains("let x = __v0;"));

        // Non-exhaustive when guard has no unconditional fallback
        let incomplete_arms = vec![
            MatchArm {
                pat: ctor1("Option", "Some", Pat::Bind("x".to_string())),
                guard: Some("x > 0".to_string()),
                body_rust: "x".to_string(),
            },
            MatchArm {
                pat: ctor0("Option", "None"),
                guard: None,
                body_rust: "0".to_string(),
            },
        ];

        let inc_report = compile_match_arms("opt", "Option", &incomplete_arms, &ctors);
        assert!(!inc_report.exhaustive);
        assert_eq!(inc_report.missing_witnesses, vec!["Some(_)"]);
        assert!(inc_report.unreachable_arms.is_empty());
    }

    #[test]
    fn unreachable_arm_detection_complete_enum_and_duplicates() {
        let ctors = sample_ctors();
        let arms = vec![
            MatchArm {
                pat: ctor0("Status", "Pending"),
                guard: None,
                body_rust: "1".to_string(),
            },
            MatchArm {
                pat: ctor0("Status", "Active"),
                guard: None,
                body_rust: "2".to_string(),
            },
            MatchArm {
                pat: ctor0("Status", "Active"),
                guard: None,
                body_rust: "22".to_string(),
            },
            MatchArm {
                pat: ctor0("Status", "Cancelled"),
                guard: None,
                body_rust: "3".to_string(),
            },
            MatchArm {
                pat: Pat::Wildcard,
                guard: None,
                body_rust: "99".to_string(),
            },
            MatchArm {
                pat: Pat::Or(Vec::new()),
                guard: None,
                body_rust: "100".to_string(),
            },
        ];

        let report = compile_match_arms("s", "Status", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert_eq!(report.unreachable_arms, vec![2, 4, 5]);
    }

    #[test]
    fn maranget_heuristic_prefers_complete_needed_column() {
        let ctors = sample_ctors();
        let arms = vec![
            MatchArm {
                pat: Pat::Tuple(vec![Pat::Wildcard, Pat::BoolLit(true), Pat::IntLit(1)]),
                guard: None,
                body_rust: "10".to_string(),
            },
            MatchArm {
                pat: Pat::Tuple(vec![Pat::Wildcard, Pat::BoolLit(false), Pat::IntLit(2)]),
                guard: None,
                body_rust: "20".to_string(),
            },
            MatchArm {
                pat: Pat::Tuple(vec![
                    ctor1("Option", "Some", Pat::Wildcard),
                    Pat::BoolLit(true),
                    Pat::Wildcard,
                ]),
                guard: None,
                body_rust: "30".to_string(),
            },
            MatchArm {
                pat: Pat::Wildcard,
                guard: None,
                body_rust: "0".to_string(),
            },
        ];

        let report = compile_match_arms("t", "(Option, bool, i64)", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.unreachable_arms.is_empty());
        // Column 1 (`t.1`, bool) is complete and needed by rows 0..3, so it must be tested first.
        match &report.tree {
            DecisionTree::Switch { scrutinee, .. } => assert_eq!(scrutinee, "t.1"),
            other => panic!("expected root Switch on t.1, got {other:?}"),
        }
    }

    #[test]
    fn unused_synthetic_binders_are_replaced_with_underscore() {
        let ctors = sample_ctors();
        let arms = vec![
            MatchArm {
                pat: ctor1("Option", "Some", Pat::Wildcard),
                guard: None,
                body_rust: "1".to_string(),
            },
            MatchArm {
                pat: ctor0("Option", "None"),
                guard: None,
                body_rust: "0".to_string(),
            },
        ];

        let report = compile_match_arms("opt", "Option", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(report.emitted_rust.contains("Some(_) => 1,"));
        assert!(!report.emitted_rust.contains("__v"));
    }

    #[test]
    fn nested_tuples_avoid_float_literal_field_projection() {
        let ctors = TypeConstructors::new();
        let arms = vec![
            MatchArm {
                pat: Pat::Tuple(vec![
                    Pat::Tuple(vec![Pat::BoolLit(true), Pat::BoolLit(false)]),
                    Pat::BoolLit(true),
                ]),
                guard: None,
                body_rust: "1".to_string(),
            },
            MatchArm {
                pat: Pat::Wildcard,
                guard: None,
                body_rust: "0".to_string(),
            },
        ];

        let report = compile_match_arms("x", "((bool, bool), bool)", &arms, &ctors);
        assert!(report.exhaustive);
        assert!(!report.emitted_rust.contains("x.0.1"));
        assert!(report.emitted_rust.contains("(x.0).1"));
    }

    #[test]
    fn integer_literals_require_default_and_handle_negatives() {
        let ctors = TypeConstructors::new();
        let arms = vec![
            MatchArm {
                pat: Pat::IntLit(-1),
                guard: None,
                body_rust: "\"neg\"".to_string(),
            },
            MatchArm {
                pat: Pat::IntLit(0),
                guard: None,
                body_rust: "\"zero\"".to_string(),
            },
        ];

        let report = compile_match_arms("n", "i64", &arms, &ctors);
        assert!(!report.exhaustive);
        assert_eq!(report.missing_witnesses, vec!["_"]);
        assert!(report.emitted_rust.contains("-1 => \"neg\","));
        assert!(report.emitted_rust.contains("0 => \"zero\","));
    }

    #[test]
    fn empty_arms_on_known_enum_synthesizes_concrete_witnesses() {
        let ctors = sample_ctors();
        let report = compile_match_arms("s", "Status", &[], &ctors);
        assert!(!report.exhaustive);
        assert_eq!(
            report.missing_witnesses,
            vec!["Pending", "Active", "Cancelled"]
        );
        assert_eq!(report.tree, DecisionTree::Fail);
    }
}
