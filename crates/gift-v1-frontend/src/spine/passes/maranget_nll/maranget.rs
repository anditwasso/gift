//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::Program;

// ============================================================================
// Part 1: Maranget (2008) Optimal Pattern Matching Decision Tree Compiler
// ============================================================================

/// Constructor signature `(name, arity, field_types)` for closed finite ADTs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CtorSig {
    pub name: String,
    pub arity: usize,
    pub field_types: Vec<Option<String>>,
}

impl CtorSig {
    /// Creates a nullary (0-arity) constructor signature.
    pub fn unit(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            arity: 0,
            field_types: Vec::new(),
        }
    }

    /// Creates a constructor signature with explicit arity and optional field type names.
    pub fn with_fields(name: impl Into<String>, field_types: Vec<Option<String>>) -> Self {
        let arity = field_types.len();
        Self {
            name: name.into(),
            arity,
            field_types,
        }
    }
}

/// Registry of closed algebraic data type constructor signatures.
///
/// Types absent from this registry (such as unbounded `Int` or `String`) are
/// treated as open signatures that always require a `default` branch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeRegistry {
    pub types: BTreeMap<String, Vec<CtorSig>>,
}

impl TypeRegistry {
    /// Creates a registry pre-populated with built-in closed `Bool` (`true`, `false`).
    pub fn with_builtins() -> Self {
        let mut reg = Self::default();
        reg.register_type("Bool", vec![CtorSig::unit("false"), CtorSig::unit("true")]);
        reg
    }

    /// Registers a closed type and its complete set of constructors.
    pub fn register_type(&mut self, type_name: impl Into<String>, ctors: Vec<CtorSig>) {
        self.types.insert(type_name.into(), ctors);
    }

    /// Builds a `TypeRegistry` from all enums and records declared in a `Program`.
    pub fn from_program(program: &Program) -> Self {
        let mut reg = Self::with_builtins();
        for e in &program.enums {
            let ctors = e
                .variants
                .iter()
                .map(|v| CtorSig::unit(v.clone()))
                .collect();
            reg.register_type(e.name.clone(), ctors);
        }
        for r in &program.records {
            let field_types = r
                .fields
                .iter()
                .map(|f| Some(f.ty.to_gift_string()))
                .collect();
            reg.register_type(
                r.name.clone(),
                vec![CtorSig::with_fields(r.name.clone(), field_types)],
            );
        }
        reg
    }

    /// Returns the registered constructors for a closed type, if known.
    pub fn constructors_of(&self, type_name: &str) -> Option<&[CtorSig]> {
        self.types.get(type_name).map(Vec::as_slice)
    }

    /// Returns field types for a specific constructor of a registered type.
    pub fn field_types_of(
        &self,
        type_name: Option<&str>,
        ctor_name: &str,
        arity: usize,
    ) -> Vec<Option<String>> {
        if let Some(ty) = type_name
            && let Some(ctors) = self.constructors_of(ty)
        {
            let mut ctor_index: BTreeMap<&str, &CtorSig> = BTreeMap::new();
            for sig in ctors {
                ctor_index.entry(sig.name.as_str()).or_insert(sig);
            }
            if let Some(&sig) = ctor_index.get(ctor_name)
                && sig.field_types.len() == arity
            {
                return sig.field_types.clone();
            }
        }
        vec![None; arity]
    }

    /// Checks whether the observed constructor names form a complete signature for `type_name`.
    pub fn is_complete_signature(
        &self,
        type_name: Option<&str>,
        seen_ctors: &BTreeMap<String, usize>,
    ) -> bool {
        let Some(ty) = type_name else {
            return false;
        };
        let Some(all_ctors) = self.constructors_of(ty) else {
            return false;
        };
        if all_ctors.is_empty() {
            return false;
        }
        all_ctors.iter().all(|c| seen_ctors.contains_key(&c.name))
    }
}

/// Nested pattern syntax for Maranget pattern matrices.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Pattern {
    /// Wildcard `_` matching any value.
    Wildcard,
    /// Constructor pattern `C(p_1, ..., p_k)`.
    Ctor { name: String, sub: Vec<Pattern> },
    /// Disjunctive or-pattern `p_1 | p_2 | ... | p_k`.
    Or(Vec<Pattern>),
}

impl Pattern {
    /// Constructs a wildcard pattern `_`.
    pub fn wildcard() -> Self {
        Self::Wildcard
    }

    /// Constructs a nullary constructor pattern `name`.
    pub fn unit(name: impl Into<String>) -> Self {
        Self::Ctor {
            name: name.into(),
            sub: Vec::new(),
        }
    }

    /// Constructs a constructor pattern `name(sub...)`.
    pub fn ctor(name: impl Into<String>, sub: Vec<Pattern>) -> Self {
        Self::Ctor {
            name: name.into(),
            sub,
        }
    }

    /// Constructs an or-pattern `p1 | p2 | ...`.
    pub fn or(alts: Vec<Pattern>) -> Self {
        Self::Or(alts)
    }

    /// Returns `true` if this pattern unconditionally matches every value.
    pub fn is_wildcard(&self) -> bool {
        match self {
            Self::Wildcard => true,
            Self::Ctor { .. } => false,
            Self::Or(alts) => alts.iter().any(Self::is_wildcard),
        }
    }

    /// Collects all head constructors `(name, arity)` exposed by this pattern.
    pub fn collect_head_ctors(&self, out: &mut BTreeMap<String, usize>) {
        match self {
            Self::Wildcard => {}
            Self::Ctor { name, sub } => {
                out.entry(name.clone()).or_insert(sub.len());
            }
            Self::Or(alts) => {
                for alt in alts {
                    alt.collect_head_ctors(out);
                }
            }
        }
    }
}

/// A single row in a Maranget `PatternMatrix`, mapped to its source `arm_idx`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternRow {
    pub patterns: Vec<Pattern>,
    pub arm_idx: usize,
}

impl PatternRow {
    pub fn new(patterns: Vec<Pattern>, arm_idx: usize) -> Self {
        Self { patterns, arm_idx }
    }
}

/// Column selection score for Maranget (2008) necessity + minimum branching factor heuristic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnHeuristicScore {
    /// Column index in the current matrix.
    pub col: usize,
    /// `true` if row 0 has a non-wildcard pattern in this column (Maranget `n` necessity).
    pub needed_by_first_row: bool,
    /// Number of leading rows before the first wildcard in this column (Maranget `p` prefix).
    pub needed_prefix_rows: usize,
    /// Total number of non-wildcard rows in this column.
    pub total_ctor_rows: usize,
    /// Branching factor = distinct head constructors + (1 if default branch is required).
    pub branching_factor: usize,
    /// Sum of sub-pattern arities across distinct head constructors (tie-breaker).
    pub arity_sum: usize,
}

/// Maranget (2008) pattern matching matrix `P` with column occurrence IDs and optional type names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternMatrix {
    pub rows: Vec<PatternRow>,
    pub col_ids: Vec<usize>,
    pub col_types: Vec<Option<String>>,
    pub next_col_id: usize,
}

impl PatternMatrix {
    /// Constructs a `PatternMatrix` from rows and optional per-column type names.
    pub fn new(rows: Vec<PatternRow>, col_types: Vec<Option<String>>) -> Self {
        let width = col_types.len();
        let col_ids = (0..width).collect();
        Self {
            rows,
            col_ids,
            col_types,
            next_col_id: width,
        }
    }

    /// Number of columns in the matrix.
    pub fn width(&self) -> usize {
        self.col_types.len()
    }

    /// Evaluates the Maranget (2008) necessity + minimum branching factor score for column `col`.
    pub fn score_column(&self, col: usize, registry: &TypeRegistry) -> ColumnHeuristicScore {
        let needed_by_first_row = self
            .rows
            .first()
            .and_then(|r| r.patterns.get(col))
            .is_some_and(|p| !p.is_wildcard());

        let mut needed_prefix_rows = 0usize;
        for row in &self.rows {
            if row.patterns.get(col).is_some_and(|p| !p.is_wildcard()) {
                needed_prefix_rows += 1;
            } else {
                break;
            }
        }

        let mut total_ctor_rows = 0usize;
        let mut head_ctors: BTreeMap<String, usize> = BTreeMap::new();
        for row in &self.rows {
            if let Some(pat) = row.patterns.get(col) {
                if !pat.is_wildcard() {
                    total_ctor_rows += 1;
                }
                pat.collect_head_ctors(&mut head_ctors);
            }
        }

        let col_ty = self.col_types.get(col).and_then(|t| t.as_deref());
        let complete = registry.is_complete_signature(col_ty, &head_ctors);
        let branching_factor = head_ctors.len() + usize::from(!complete);
        let arity_sum: usize = head_ctors.values().copied().sum();

        ColumnHeuristicScore {
            col,
            needed_by_first_row,
            needed_prefix_rows,
            total_ctor_rows,
            branching_factor,
            arity_sum,
        }
    }

    /// Selects the optimal scrutinee column using Maranget's necessity + minimum branching
    /// factor heuristic (`nb` / `qba`):
    /// 1. Prefer columns needed by row 0 (`needed_by_first_row == true`).
    /// 2. Minimize `branching_factor` (distinct head constructors + default branch if incomplete).
    /// 3. Maximize `needed_prefix_rows` (Maranget's `p` heuristic).
    /// 4. Minimize `arity_sum`, then leftmost column index for strict determinism.
    pub fn select_column(&self, registry: &TypeRegistry) -> usize {
        if self.width() <= 1 {
            return 0;
        }
        let mut best_score = self.score_column(0, registry);
        for col in 1..self.width() {
            let cand = self.score_column(col, registry);
            let better = match (cand.needed_by_first_row, best_score.needed_by_first_row) {
                (true, false) => true,
                (false, true) => false,
                _ => {
                    if cand.branching_factor != best_score.branching_factor {
                        cand.branching_factor < best_score.branching_factor
                    } else if cand.needed_prefix_rows != best_score.needed_prefix_rows {
                        cand.needed_prefix_rows > best_score.needed_prefix_rows
                    } else if cand.total_ctor_rows != best_score.total_ctor_rows {
                        cand.total_ctor_rows > best_score.total_ctor_rows
                    } else if cand.arity_sum != best_score.arity_sum {
                        cand.arity_sum < best_score.arity_sum
                    } else {
                        cand.col < best_score.col
                    }
                }
            };
            if better {
                best_score = cand;
            }
        }
        best_score.col
    }

    /// Matrix specialization `S(c, P)` at column `col` for constructor `ctor_name` of `arity`.
    ///
    /// - Rows with `Ctor { name == ctor_name, sub }` replace column `col` with `sub`.
    /// - Rows with `Wildcard` replace column `col` with `arity` wildcards.
    /// - Rows with `Or(alts)` expand each matching alternative in order.
    /// - Rows with a different constructor are dropped.
    pub fn specialize(
        &self,
        col: usize,
        ctor_name: &str,
        arity: usize,
        sub_types: &[Option<String>],
    ) -> PatternMatrix {
        let mut new_rows = Vec::new();
        for row in &self.rows {
            if let Some(pat) = row.patterns.get(col) {
                specialize_pattern_into(pat, row, col, ctor_name, arity, &mut new_rows);
            }
        }

        let mut new_col_ids = Vec::with_capacity(self.col_ids.len().saturating_sub(1) + arity);
        let mut new_col_types = Vec::with_capacity(self.col_types.len().saturating_sub(1) + arity);
        let mut next_id = self.next_col_id;

        for (idx, (&cid, cty)) in self.col_ids.iter().zip(self.col_types.iter()).enumerate() {
            if idx == col {
                for sub_idx in 0..arity {
                    new_col_ids.push(next_id);
                    next_id += 1;
                    new_col_types.push(sub_types.get(sub_idx).cloned().flatten());
                }
            } else {
                new_col_ids.push(cid);
                new_col_types.push(cty.clone());
            }
        }

        PatternMatrix {
            rows: new_rows,
            col_ids: new_col_ids,
            col_types: new_col_types,
            next_col_id: next_id,
        }
    }

    /// Default matrix `D(P)` at column `col`.
    ///
    /// Retains only rows whose column `col` is `Wildcard` (or an `Or` containing a `Wildcard`),
    /// removing column `col`.
    pub fn default_matrix(&self, col: usize) -> PatternMatrix {
        let mut new_rows = Vec::new();
        for row in &self.rows {
            if row.patterns.get(col).is_some_and(Pattern::is_wildcard) {
                let mut pats = Vec::with_capacity(row.patterns.len().saturating_sub(1));
                for (idx, p) in row.patterns.iter().enumerate() {
                    if idx != col {
                        pats.push(p.clone());
                    }
                }
                new_rows.push(PatternRow::new(pats, row.arm_idx));
            }
        }

        let mut new_col_ids = Vec::with_capacity(self.col_ids.len().saturating_sub(1));
        let mut new_col_types = Vec::with_capacity(self.col_types.len().saturating_sub(1));
        for (idx, (&cid, cty)) in self.col_ids.iter().zip(self.col_types.iter()).enumerate() {
            if idx != col {
                new_col_ids.push(cid);
                new_col_types.push(cty.clone());
            }
        }

        PatternMatrix {
            rows: new_rows,
            col_ids: new_col_ids,
            col_types: new_col_types,
            next_col_id: self.next_col_id,
        }
    }

    /// Compiles this pattern matrix into a Maranget (2008) optimal [`DecisionTree`].
    pub fn compile(&self, registry: &TypeRegistry) -> DecisionTree {
        if self.rows.is_empty() {
            return DecisionTree::Fail;
        }
        if self.rows[0].patterns.iter().all(Pattern::is_wildcard) {
            return DecisionTree::Leaf {
                arm_idx: self.rows[0].arm_idx,
            };
        }

        let col = self.select_column(registry);
        let scrutinee_col = self.col_ids.get(col).copied().unwrap_or(col);
        let col_ty = self.col_types.get(col).and_then(|t| t.as_deref());

        let mut head_ctors: BTreeMap<String, usize> = BTreeMap::new();
        for row in &self.rows {
            if let Some(pat) = row.patterns.get(col) {
                pat.collect_head_ctors(&mut head_ctors);
            }
        }

        let complete = registry.is_complete_signature(col_ty, &head_ctors);

        let mut cases = Vec::with_capacity(head_ctors.len());
        for (ctor_name, arity) in &head_ctors {
            let sub_types = registry.field_types_of(col_ty, ctor_name, *arity);
            let specialized = self.specialize(col, ctor_name, *arity, &sub_types);
            let subtree = specialized.compile(registry);
            cases.push((ctor_name.clone(), subtree));
        }

        let default = if complete {
            None
        } else {
            let def_mat = self.default_matrix(col);
            Some(Box::new(def_mat.compile(registry)))
        };

        DecisionTree::Switch {
            scrutinee_col,
            cases,
            default,
        }
    }
}

fn specialize_pattern_into(
    pat: &Pattern,
    row: &PatternRow,
    col: usize,
    ctor_name: &str,
    arity: usize,
    out: &mut Vec<PatternRow>,
) {
    match pat {
        Pattern::Wildcard => {
            let mut pats = Vec::with_capacity(row.patterns.len().saturating_sub(1) + arity);
            for (idx, p) in row.patterns.iter().enumerate() {
                if idx == col {
                    for _ in 0..arity {
                        pats.push(Pattern::Wildcard);
                    }
                } else {
                    pats.push(p.clone());
                }
            }
            out.push(PatternRow::new(pats, row.arm_idx));
        }
        Pattern::Ctor { name, sub } => {
            if name == ctor_name {
                let mut pats = Vec::with_capacity(row.patterns.len().saturating_sub(1) + arity);
                for (idx, p) in row.patterns.iter().enumerate() {
                    if idx == col {
                        for sub_idx in 0..arity {
                            pats.push(sub.get(sub_idx).cloned().unwrap_or(Pattern::Wildcard));
                        }
                    } else {
                        pats.push(p.clone());
                    }
                }
                out.push(PatternRow::new(pats, row.arm_idx));
            }
        }
        Pattern::Or(alts) => {
            for alt in alts {
                specialize_pattern_into(alt, row, col, ctor_name, arity, out);
            }
        }
    }
}

/// Compiled Maranget (2008) decision tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecisionTree {
    /// Successful match selecting arm `arm_idx`.
    Leaf { arm_idx: usize },
    /// Constructor test on column occurrence `scrutinee_col`.
    Switch {
        scrutinee_col: usize,
        cases: Vec<(String, DecisionTree)>,
        default: Option<Box<DecisionTree>>,
    },
    /// Unmatched input witness (indicates non-exhaustiveness).
    Fail,
}

impl DecisionTree {
    /// Statically determines whether the compiled match is exhaustive
    /// (true iff no `DecisionTree::Fail` leaf is reachable).
    pub fn is_exhaustive(&self) -> bool {
        match self {
            Self::Leaf { .. } => true,
            Self::Fail => false,
            Self::Switch { cases, default, .. } => {
                cases.iter().all(|(_, sub)| sub.is_exhaustive())
                    && default.as_deref().is_none_or(Self::is_exhaustive)
            }
        }
    }

    /// Collects all arm indices reachable by at least one `Leaf` in the decision tree.
    pub fn reachable_arms(&self) -> BTreeSet<usize> {
        let mut set = BTreeSet::new();
        self.collect_reachable_arms(&mut set);
        set
    }

    fn collect_reachable_arms(&self, out: &mut BTreeSet<usize>) {
        match self {
            Self::Leaf { arm_idx } => {
                out.insert(*arm_idx);
            }
            Self::Fail => {}
            Self::Switch { cases, default, .. } => {
                for (_, sub) in cases {
                    sub.collect_reachable_arms(out);
                }
                if let Some(def) = default {
                    def.collect_reachable_arms(out);
                }
            }
        }
    }

    /// Returns all arm indices in `0..total_arms` that are statically unreachable (redundant).
    pub fn unreachable_arms(&self, total_arms: usize) -> Vec<usize> {
        let reachable = self.reachable_arms();
        (0..total_arms)
            .filter(|idx| !reachable.contains(idx))
            .collect()
    }

    /// Returns the maximum number of runtime constructor tests (`Switch` nodes) along any path.
    pub fn max_depth(&self) -> usize {
        match self {
            Self::Leaf { .. } | Self::Fail => 0,
            Self::Switch { cases, default, .. } => {
                let mut deepest = 0usize;
                for (_, sub) in cases {
                    deepest = deepest.max(sub.max_depth());
                }
                if let Some(def) = default {
                    deepest = deepest.max(def.max_depth());
                }
                1 + deepest
            }
        }
    }
}

/// Convenience entry point for compiling a `PatternMatrix` directly into a `DecisionTree`.
pub fn compile_decision_tree(matrix: &PatternMatrix, registry: &TypeRegistry) -> DecisionTree {
    matrix.compile(registry)
}

