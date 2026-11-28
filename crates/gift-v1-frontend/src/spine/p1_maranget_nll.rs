// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! P-1 Maranget (2008) Optimal Pattern Matching Decision Tree Compiler &
//! MVS-2A Non-Lexical Lifetimes (NLL) Borrow/Move Analyzer (`p1_maranget_nll`).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` (zero `unsafe`)
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections
//!
//!   Zero floating-point types or operations
//!
//!   Maranget (2008) necessity + minimum branching-factor column selection heuristic,
//!   exact matrix specialization (`specialize`) and default matrix (`default_matrix`),
//!   static exhaustiveness (`is_exhaustive`), and unreachable arm detection (`unreachable_arms`)
//!
//!   MVS-2A CFG-based Non-Lexical Lifetimes (NLL) liveness & ownership state tracking
//!   (`Owned`, `SharedBorrowed`, `MutBorrowed`, `Moved`) with zero runtime RC/GC

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::{Block, Expr, FnDecl, Program, Stmt, Type};

// ============================================================================
// Diagnostic Codes
// ============================================================================

/// Emitted when a `match` expression's compiled decision tree contains a `Fail` leaf.
pub const ERR_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";

/// Emitted when a `match` arm is never reached by any `Leaf` in the decision tree.
pub const WARN_PAT_REDUNDANT: &str = "W-PAT-REDUNDANT";

/// Emitted when a non-Copy variable is moved more than once without re-initialization.
pub const ERR_NLL_MOVE_AFTER_MOVE: &str = "E-NLL-MOVE-AFTER-MOVE";

/// Emitted when a variable is read or borrowed after its ownership was moved out.
pub const ERR_NLL_USE_AFTER_MOVE: &str = "E-NLL-USE-AFTER-MOVE";

/// Emitted when a mutable borrow overlaps a live shared or mutable borrow.
pub const ERR_NLL_MUT_BORROW_OVERLAP: &str = "E-NLL-MUT-BORROW-OVERLAP";

/// Emitted when a variable is moved while an NLL loan on it is still live.
pub const ERR_NLL_MOVE_WHILE_BORROWED: &str = "E-NLL-MOVE-WHILE-BORROWED";

/// Emitted when a variable is mutated/re-assigned while an NLL loan on it is still live.
pub const ERR_NLL_ASSIGN_WHILE_BORROWED: &str = "E-NLL-ASSIGN-WHILE-BORROWED";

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

// ============================================================================
// Part 2: MVS-2A Non-Lexical Lifetimes (NLL) Borrow & Move Analyzer
// ============================================================================

/// MVS-2A per-local ownership and NLL borrow state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OwnershipState {
    /// Local owns its value with zero active borrows.
    Owned,
    /// Local has `n >= 1` active non-lexical shared (`&`) borrows.
    SharedBorrowed(usize),
    /// Local has an exclusive non-lexical mutable (`&mut`) borrow.
    MutBorrowed,
    /// Ownership has been moved out; subsequent moves or reads are illegal until re-assigned.
    Moved,
}

impl OwnershipState {
    /// Conservative lattice join at CFG merge points (sound over-approximation).
    pub fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Moved, _) | (_, Self::Moved) => Self::Moved,
            (Self::MutBorrowed, _) | (_, Self::MutBorrowed) => Self::MutBorrowed,
            (Self::SharedBorrowed(a), Self::SharedBorrowed(b)) => Self::SharedBorrowed(a.max(b)),
            (Self::SharedBorrowed(n), Self::Owned) | (Self::Owned, Self::SharedBorrowed(n)) => {
                Self::SharedBorrowed(n)
            }
            (Self::Owned, Self::Owned) => Self::Owned,
        }
    }

    pub fn is_borrowed(self) -> bool {
        matches!(self, Self::SharedBorrowed(_) | Self::MutBorrowed)
    }
}

/// Kind of an active MVS-2A NLL loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NllLoanKind {
    Shared,
    Mutable,
}

/// Active NLL loan tracking its borrowed target variable and mutability.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NllLoan {
    pub target: String,
    pub kind: NllLoanKind,
}

/// Classification of MVS-2A NLL borrow and move violations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NllViolationKind {
    /// Moving a non-Copy local whose ownership was already moved out.
    MoveAfterMove,
    /// Acquiring a `&mut` borrow while a `&` or `&mut` borrow is still live, or reading/borrowing while `&mut` is live.
    MutBorrowOverlap,
    /// Reading or borrowing a local whose ownership was moved out.
    UseAfterMove,
    /// Moving a local while an NLL loan on it is still live.
    MoveWhileBorrowed,
    /// Re-assigning/mutating a local while an NLL loan on it is still live.
    AssignWhileBorrowed,
}

impl NllViolationKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::MoveAfterMove => ERR_NLL_MOVE_AFTER_MOVE,
            Self::MutBorrowOverlap => ERR_NLL_MUT_BORROW_OVERLAP,
            Self::UseAfterMove => ERR_NLL_USE_AFTER_MOVE,
            Self::MoveWhileBorrowed => ERR_NLL_MOVE_WHILE_BORROWED,
            Self::AssignWhileBorrowed => ERR_NLL_ASSIGN_WHILE_BORROWED,
        }
    }
}

/// Structured MVS-2A NLL borrow-checker diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NllDiagnostic {
    pub code: String,
    pub kind: NllViolationKind,
    pub function: String,
    pub variable: String,
    pub block_id: usize,
    pub point_idx: usize,
    pub message: String,
}

impl fmt::Display for NllDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] fn `{}` bb{}#{}: {} (`{}`)",
            self.code, self.function, self.block_id, self.point_idx, self.message, self.variable
        )
    }
}

/// Control-flow point operation analyzed by the MVS-2A NLL engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NllOp {
    /// Declare and initialize a local variable in `Owned` state.
    Declare { var: String, is_copy: bool },
    /// Read/use a local variable without moving ownership (requires not `Moved` and not `MutBorrowed`).
    UseValue { var: String },
    /// Move ownership out of a local variable (`Owned -> Moved` if non-Copy).
    Move { var: String },
    /// Acquire a non-lexical shared borrow (`&target`) bound to `loan_id`.
    SharedBorrow { target: String, loan_id: String },
    /// Acquire a non-lexical exclusive mutable borrow (`&mut target`) bound to `loan_id`.
    MutBorrow { target: String, loan_id: String },
    /// Use an active loan `loan_id` (extends NLL liveness up to this program point).
    UseLoan { loan_id: String },
    /// Re-assign / re-initialize a local variable (`Moved | Owned -> Owned`; rejects if borrowed).
    Assign { var: String },
}

/// Basic block in the MVS-2A NLL control-flow graph.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NllBlock {
    pub id: usize,
    pub ops: Vec<NllOp>,
    pub successors: Vec<usize>,
}

/// Control-flow graph for a single function analyzed by MVS-2A NLL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NllCfg {
    pub function: String,
    pub entry: usize,
    pub blocks: BTreeMap<usize, NllBlock>,
}

impl NllCfg {
    /// Creates a new CFG with an empty entry block `0`.
    pub fn new(function: impl Into<String>) -> Self {
        let mut blocks = BTreeMap::new();
        blocks.insert(
            0,
            NllBlock {
                id: 0,
                ops: Vec::new(),
                successors: Vec::new(),
            },
        );
        Self {
            function: function.into(),
            entry: 0,
            blocks,
        }
    }

    /// Allocates a fresh basic block and returns its ID.
    pub fn new_block(&mut self) -> usize {
        let id = self.blocks.len();
        self.blocks.insert(
            id,
            NllBlock {
                id,
                ops: Vec::new(),
                successors: Vec::new(),
            },
        );
        id
    }

    /// Appends an operation to block `block_id`.
    pub fn push_op(&mut self, block_id: usize, op: NllOp) {
        if let Some(bb) = self.blocks.get_mut(&block_id) {
            bb.ops.push(op);
        }
    }

    /// Adds a directed CFG edge `from -> to` (deduplicated).
    pub fn add_edge(&mut self, from: usize, to: usize) {
        if let Some(bb) = self.blocks.get_mut(&from)
            && !bb.successors.contains(&to)
        {
            bb.successors.push(to);
        }
    }
}

/// Abstract ownership/loan state at a CFG point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct NllState {
    vars: BTreeMap<String, OwnershipState>,
    is_copy: BTreeMap<String, bool>,
    loans: BTreeMap<String, NllLoan>,
}

impl NllState {
    fn join(&self, other: &Self) -> Self {
        let mut vars = self.vars.clone();
        for (k, &v) in &other.vars {
            vars.entry(k.clone())
                .and_modify(|cur| *cur = cur.join(v))
                .or_insert(v);
        }
        let mut is_copy = self.is_copy.clone();
        for (k, &v) in &other.is_copy {
            is_copy
                .entry(k.clone())
                .and_modify(|cur| *cur = *cur && v)
                .or_insert(v);
        }
        let mut loans = self.loans.clone();
        for (k, v) in &other.loans {
            loans
                .entry(k.clone())
                .and_modify(|cur| {
                    if v.kind == NllLoanKind::Mutable {
                        cur.kind = NllLoanKind::Mutable;
                    }
                })
                .or_insert_with(|| v.clone());
        }
        let mut joined = Self {
            vars,
            is_copy,
            loans,
        };
        joined.recompute_borrow_states();
        joined
    }

    /// Releases every active loan that is not live after the current program point (NLL rule).
    fn release_dead_loans(&mut self, live_after: &BTreeSet<String>) {
        let dead: Vec<String> = self
            .loans
            .keys()
            .filter(|loan_id| !live_after.contains(*loan_id))
            .cloned()
            .collect();
        if dead.is_empty() {
            return;
        }
        for loan_id in dead {
            self.loans.remove(&loan_id);
        }
        self.recompute_borrow_states();
    }

    /// Synchronizes `SharedBorrowed` / `MutBorrowed` / `Owned` states with active `self.loans`
    /// while preserving `Moved` states.
    fn recompute_borrow_states(&mut self) {
        let mut mut_targets: BTreeSet<String> = BTreeSet::new();
        let mut shr_counts: BTreeMap<String, usize> = BTreeMap::new();
        for loan in self.loans.values() {
            match loan.kind {
                NllLoanKind::Mutable => {
                    mut_targets.insert(loan.target.clone());
                }
                NllLoanKind::Shared => {
                    *shr_counts.entry(loan.target.clone()).or_insert(0) += 1;
                }
            }
        }
        for (var, state) in &mut self.vars {
            if *state == OwnershipState::Moved {
                continue;
            }
            if mut_targets.contains(var) {
                *state = OwnershipState::MutBorrowed;
            } else if let Some(&cnt) = shr_counts.get(var) {
                *state = OwnershipState::SharedBorrowed(cnt);
            } else {
                *state = OwnershipState::Owned;
            }
        }
    }
}

/// Output of MVS-2A NLL analysis for a single function CFG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NllFunctionReport {
    pub function: String,
    pub clean: bool,
    pub diagnostics: Vec<NllDiagnostic>,
    pub exit_states: BTreeMap<String, OwnershipState>,
}

/// MVS-2A Non-Lexical Lifetimes (NLL) Borrow & Move Analyzer.
pub struct NllAnalyzer;

impl NllAnalyzer {
    /// Computes backward loan liveness across the CFG and returns:
    /// `live_after[block_id][op_idx]` = set of `loan_id`s live strictly after `(block_id, op_idx)`.
    fn compute_loan_liveness(cfg: &NllCfg) -> BTreeMap<usize, Vec<BTreeSet<String>>> {
        let mut live_in: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        let mut live_out: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for &bid in cfg.blocks.keys() {
            live_in.insert(bid, BTreeSet::new());
            live_out.insert(bid, BTreeSet::new());
        }

        // Backward fixed-point iteration over basic blocks.
        let mut changed = true;
        let max_iters = cfg.blocks.len().saturating_mul(8).max(16);
        let mut iter = 0usize;
        while changed && iter < max_iters {
            changed = false;
            iter += 1;
            for (&bid, bb) in cfg.blocks.iter().rev() {
                let mut out_set = BTreeSet::new();
                for &succ in &bb.successors {
                    if let Some(succ_in) = live_in.get(&succ) {
                        out_set.extend(succ_in.iter().cloned());
                    }
                }
                let mut cur = out_set.clone();
                for op in bb.ops.iter().rev() {
                    match op {
                        NllOp::UseLoan { loan_id } => {
                            cur.insert(loan_id.clone());
                        }
                        NllOp::SharedBorrow { loan_id, .. } | NllOp::MutBorrow { loan_id, .. } => {
                            cur.remove(loan_id);
                        }
                        NllOp::Declare { .. }
                        | NllOp::UseValue { .. }
                        | NllOp::Move { .. }
                        | NllOp::Assign { .. } => {}
                    }
                }
                if live_out.get(&bid) != Some(&out_set) {
                    live_out.insert(bid, out_set);
                    changed = true;
                }
                if live_in.get(&bid) != Some(&cur) {
                    live_in.insert(bid, cur);
                    changed = true;
                }
            }
        }

        // Compute per-point `live_after` sets within each basic block.
        let mut per_point_after: BTreeMap<usize, Vec<BTreeSet<String>>> = BTreeMap::new();
        for (&bid, bb) in &cfg.blocks {
            let mut after_vec = vec![BTreeSet::new(); bb.ops.len()];
            let mut cur = live_out.get(&bid).cloned().unwrap_or_default();
            for (idx, op) in bb.ops.iter().enumerate().rev() {
                after_vec[idx] = cur.clone();
                match op {
                    NllOp::UseLoan { loan_id } => {
                        cur.insert(loan_id.clone());
                    }
                    NllOp::SharedBorrow { loan_id, .. } | NllOp::MutBorrow { loan_id, .. } => {
                        cur.remove(loan_id);
                    }
                    NllOp::Declare { .. }
                    | NllOp::UseValue { .. }
                    | NllOp::Move { .. }
                    | NllOp::Assign { .. } => {}
                }
            }
            per_point_after.insert(bid, after_vec);
        }
        per_point_after
    }

    /// Runs MVS-2A NLL borrow & move dataflow analysis over `cfg`.
    pub fn analyze(cfg: &NllCfg) -> NllFunctionReport {
        let live_after = Self::compute_loan_liveness(cfg);

        // Step 1: Forward fixed-point iteration to compute sound block-entry states.
        let mut in_states: BTreeMap<usize, NllState> = BTreeMap::new();
        in_states.insert(cfg.entry, NllState::default());

        let max_iters = cfg.blocks.len().saturating_mul(8).max(16);
        let mut changed = true;
        let mut iter = 0usize;
        while changed && iter < max_iters {
            changed = false;
            iter += 1;
            let block_ids: Vec<usize> = cfg.blocks.keys().copied().collect();
            for bid in block_ids {
                let Some(entry_state) = in_states.get(&bid).cloned() else {
                    continue;
                };
                let Some(bb) = cfg.blocks.get(&bid) else {
                    continue;
                };
                let mut state = entry_state;
                let mut sink = BTreeSet::new();
                Self::transfer_block(
                    &cfg.function,
                    bb,
                    live_after.get(&bid),
                    &mut state,
                    &mut sink,
                );
                for &succ in &bb.successors {
                    let merged = match in_states.get(&succ) {
                        Some(existing) => existing.join(&state),
                        None => state.clone(),
                    };
                    if in_states.get(&succ) != Some(&merged) {
                        in_states.insert(succ, merged);
                        changed = true;
                    }
                }
            }
        }

        // Step 2: Final diagnostic collection pass using converged entry states.
        let mut diags: BTreeSet<NllDiagnostic> = BTreeSet::new();
        let mut exit_states: BTreeMap<String, OwnershipState> = BTreeMap::new();
        for (&bid, bb) in &cfg.blocks {
            let Some(mut state) = in_states.get(&bid).cloned() else {
                continue;
            };
            Self::transfer_block(
                &cfg.function,
                bb,
                live_after.get(&bid),
                &mut state,
                &mut diags,
            );
            if bb.successors.is_empty() {
                for (k, v) in state.vars {
                    exit_states
                        .entry(k)
                        .and_modify(|cur| *cur = cur.join(v))
                        .or_insert(v);
                }
            }
        }

        let diagnostics: Vec<NllDiagnostic> = diags.into_iter().collect();
        NllFunctionReport {
            function: cfg.function.clone(),
            clean: diagnostics.is_empty(),
            diagnostics,
            exit_states,
        }
    }

    fn transfer_block(
        func_name: &str,
        bb: &NllBlock,
        live_after_block: Option<&Vec<BTreeSet<String>>>,
        state: &mut NllState,
        diags: &mut BTreeSet<NllDiagnostic>,
    ) {
        let empty_set = BTreeSet::new();
        for (pt_idx, op) in bb.ops.iter().enumerate() {
            match op {
                NllOp::Declare { var, is_copy } => {
                    state.vars.insert(var.clone(), OwnershipState::Owned);
                    state.is_copy.insert(var.clone(), *is_copy);
                }
                NllOp::UseValue { var } => {
                    if let Some(&cur) = state.vars.get(var) {
                        match cur {
                            OwnershipState::Moved => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::UseAfterMove.code().to_string(),
                                    kind: NllViolationKind::UseAfterMove,
                                    function: func_name.to_string(),
                                    variable: var.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message: "use of moved value".to_string(),
                                });
                            }
                            OwnershipState::MutBorrowed => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::MutBorrowOverlap.code().to_string(),
                                    kind: NllViolationKind::MutBorrowOverlap,
                                    function: func_name.to_string(),
                                    variable: var.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message: "cannot read variable while mutably borrowed"
                                        .to_string(),
                                });
                            }
                            OwnershipState::Owned | OwnershipState::SharedBorrowed(_) => {}
                        }
                    }
                }
                NllOp::Move { var } => {
                    let is_copy = state.is_copy.get(var).copied().unwrap_or(false);
                    if let Some(&cur) = state.vars.get(var) {
                        match cur {
                            OwnershipState::Moved => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::MoveAfterMove.code().to_string(),
                                    kind: NllViolationKind::MoveAfterMove,
                                    function: func_name.to_string(),
                                    variable: var.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message: "value moved again after previous move".to_string(),
                                });
                            }
                            OwnershipState::SharedBorrowed(_) | OwnershipState::MutBorrowed => {
                                if !is_copy {
                                    diags.insert(NllDiagnostic {
                                        code: NllViolationKind::MoveWhileBorrowed
                                            .code()
                                            .to_string(),
                                        kind: NllViolationKind::MoveWhileBorrowed,
                                        function: func_name.to_string(),
                                        variable: var.clone(),
                                        block_id: bb.id,
                                        point_idx: pt_idx,
                                        message: "cannot move value while an NLL borrow is active"
                                            .to_string(),
                                    });
                                } else if cur == OwnershipState::MutBorrowed {
                                    diags.insert(NllDiagnostic {
                                        code: NllViolationKind::MutBorrowOverlap.code().to_string(),
                                        kind: NllViolationKind::MutBorrowOverlap,
                                        function: func_name.to_string(),
                                        variable: var.clone(),
                                        block_id: bb.id,
                                        point_idx: pt_idx,
                                        message: "cannot copy value while mutably borrowed"
                                            .to_string(),
                                    });
                                }
                            }
                            OwnershipState::Owned => {
                                if !is_copy {
                                    state.vars.insert(var.clone(), OwnershipState::Moved);
                                }
                            }
                        }
                    }
                }
                NllOp::SharedBorrow { target, loan_id } => {
                    if let Some(&cur) = state.vars.get(target) {
                        match cur {
                            OwnershipState::Moved => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::UseAfterMove.code().to_string(),
                                    kind: NllViolationKind::UseAfterMove,
                                    function: func_name.to_string(),
                                    variable: target.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message: "cannot borrow moved value".to_string(),
                                });
                            }
                            OwnershipState::MutBorrowed => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::MutBorrowOverlap.code().to_string(),
                                    kind: NllViolationKind::MutBorrowOverlap,
                                    function: func_name.to_string(),
                                    variable: target.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message:
                                        "cannot create shared borrow while mutable borrow is active"
                                            .to_string(),
                                });
                            }
                            OwnershipState::Owned | OwnershipState::SharedBorrowed(_) => {
                                state.loans.insert(
                                    loan_id.clone(),
                                    NllLoan {
                                        target: target.clone(),
                                        kind: NllLoanKind::Shared,
                                    },
                                );
                                state.recompute_borrow_states();
                            }
                        }
                    }
                }
                NllOp::MutBorrow { target, loan_id } => {
                    if let Some(&cur) = state.vars.get(target) {
                        match cur {
                            OwnershipState::Moved => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::UseAfterMove.code().to_string(),
                                    kind: NllViolationKind::UseAfterMove,
                                    function: func_name.to_string(),
                                    variable: target.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message: "cannot mutably borrow moved value".to_string(),
                                });
                            }
                            OwnershipState::SharedBorrowed(_) | OwnershipState::MutBorrowed => {
                                diags.insert(NllDiagnostic {
                                    code: NllViolationKind::MutBorrowOverlap.code().to_string(),
                                    kind: NllViolationKind::MutBorrowOverlap,
                                    function: func_name.to_string(),
                                    variable: target.clone(),
                                    block_id: bb.id,
                                    point_idx: pt_idx,
                                    message: "mutable borrow overlaps an existing live borrow"
                                        .to_string(),
                                });
                            }
                            OwnershipState::Owned => {
                                state.loans.insert(
                                    loan_id.clone(),
                                    NllLoan {
                                        target: target.clone(),
                                        kind: NllLoanKind::Mutable,
                                    },
                                );
                                state.recompute_borrow_states();
                            }
                        }
                    }
                }
                NllOp::UseLoan { .. } => {}
                NllOp::Assign { var } => {
                    if let Some(&cur) = state.vars.get(var) {
                        if cur.is_borrowed() {
                            diags.insert(NllDiagnostic {
                                code: NllViolationKind::AssignWhileBorrowed.code().to_string(),
                                kind: NllViolationKind::AssignWhileBorrowed,
                                function: func_name.to_string(),
                                variable: var.clone(),
                                block_id: bb.id,
                                point_idx: pt_idx,
                                message: "cannot assign to variable while it is borrowed"
                                    .to_string(),
                            });
                        } else {
                            state.vars.insert(var.clone(), OwnershipState::Owned);
                        }
                    }
                }
            }

            // NLL early release: drop any loan not live strictly after this program point.
            let live_set = live_after_block
                .and_then(|v| v.get(pt_idx))
                .unwrap_or(&empty_set);
            state.release_dead_loans(live_set);
        }
    }
}

// ============================================================================
// Part 3: Program-Level P-1 Analysis Entry Point
// ============================================================================

/// Combined summary report for P-1 Maranget pattern-match compilation and
/// MVS-2A Non-Lexical Lifetimes (NLL) borrow/move analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1MarangetNllReport {
    pub maranget_exhaustive: bool,
    pub max_decision_depth: usize,
    pub unreachable_arms: usize,
    pub nll_borrow_clean: bool,
    pub diagnostics: Vec<String>,
}

/// Main P-1 analysis entry point: runs Maranget (2008) optimal decision-tree
/// compilation across all `match` expressions and MVS-2A NLL borrow/move
/// analysis across all functions in `program`.
pub fn analyze_p1_maranget_and_nll(program: &crate::Program) -> P1MarangetNllReport {
    let registry = TypeRegistry::from_program(program);
    let mut maranget_exhaustive = true;
    let mut max_decision_depth = 0usize;
    let mut unreachable_arms = 0usize;
    let mut diagnostics = Vec::new();

    // 1. Maranget (2008) decision-tree analysis across all functions and designs.
    for func in &program.functions {
        analyze_block_matches(
            &func.name,
            &func.body,
            &registry,
            &mut maranget_exhaustive,
            &mut max_decision_depth,
            &mut unreachable_arms,
            &mut diagnostics,
        );
    }
    for design in &program.designs {
        for tr in &design.transitions {
            let scope = format!("{}.{}", design.name, tr.cmd_name);
            if let Some(guard) = &tr.guard {
                analyze_expr_matches(
                    &scope,
                    guard,
                    &registry,
                    &mut maranget_exhaustive,
                    &mut max_decision_depth,
                    &mut unreachable_arms,
                    &mut diagnostics,
                );
            }
            for (_, upd) in &tr.updates {
                analyze_expr_matches(
                    &scope,
                    upd,
                    &registry,
                    &mut maranget_exhaustive,
                    &mut max_decision_depth,
                    &mut unreachable_arms,
                    &mut diagnostics,
                );
            }
        }
    }

    // 2. MVS-2A NLL borrow & move analysis across all functions.
    let copy_oracle = CopyTypeOracle::from_program(program);
    let mut nll_borrow_clean = true;
    for func in &program.functions {
        let cfg = lower_fn_to_nll_cfg(func, &copy_oracle);
        let report = NllAnalyzer::analyze(&cfg);
        if !report.clean {
            nll_borrow_clean = false;
            for diag in report.diagnostics {
                diagnostics.push(diag.to_string());
            }
        }
    }

    P1MarangetNllReport {
        maranget_exhaustive,
        max_decision_depth,
        unreachable_arms,
        nll_borrow_clean,
        diagnostics,
    }
}

fn analyze_block_matches(
    scope: &str,
    block: &Block,
    registry: &TypeRegistry,
    exhaustive: &mut bool,
    max_depth: &mut usize,
    unreachable_total: &mut usize,
    diagnostics: &mut Vec<String>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                analyze_expr_matches(
                    scope,
                    value,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
            Stmt::For {
                start, end, body, ..
            } => {
                analyze_expr_matches(
                    scope,
                    start,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
                analyze_expr_matches(
                    scope,
                    end,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
                analyze_block_matches(
                    scope,
                    body,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
            Stmt::Expr { expr, .. } => {
                analyze_expr_matches(
                    scope,
                    expr,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
    }
    if let Some(tail) = &block.tail {
        analyze_expr_matches(
            scope,
            tail,
            registry,
            exhaustive,
            max_depth,
            unreachable_total,
            diagnostics,
        );
    }
}

fn analyze_expr_matches(
    scope: &str,
    expr: &Expr,
    registry: &TypeRegistry,
    exhaustive: &mut bool,
    max_depth: &mut usize,
    unreachable_total: &mut usize,
    diagnostics: &mut Vec<String>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            analyze_expr_matches(
                scope,
                inner,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            analyze_expr_matches(
                scope,
                lhs,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
            analyze_expr_matches(
                scope,
                rhs,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            analyze_expr_matches(
                scope,
                cond,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
            analyze_expr_matches(
                scope,
                then_expr,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
            analyze_expr_matches(
                scope,
                else_expr,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                analyze_expr_matches(
                    scope,
                    arg,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                analyze_expr_matches(
                    scope,
                    val,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
        Expr::Match { scrutinee, arms } => {
            analyze_expr_matches(
                scope,
                scrutinee,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );

            let mut named_arms: BTreeMap<usize, &str> = BTreeMap::new();
            for (idx, arm) in arms.iter().enumerate() {
                if arm.enum_name != "_" && !arm.enum_name.is_empty() {
                    named_arms.insert(idx, arm.enum_name.as_str());
                }
            }
            let inferred_ty = named_arms
                .values()
                .next()
                .map(|ty| (*ty).to_owned())
                .or_else(|| {
                    let first_ctor = arms.iter().find_map(|a| a.variant.strip_prefix('.'))?;
                    registry.types.iter().find_map(|(ty_name, ctors)| {
                        if ctors.iter().any(|c| c.name == first_ctor) {
                            Some(ty_name.clone())
                        } else {
                            None
                        }
                    })
                });

            let rows: Vec<PatternRow> = arms
                .iter()
                .enumerate()
                .map(|(idx, arm)| {
                    let pat = if (arm.enum_name == "_" && !arm.variant.starts_with('.'))
                        || arm.variant == "_"
                    {
                        Pattern::Wildcard
                    } else {
                        Pattern::unit(arm.variant.trim_start_matches('.').to_string())
                    };
                    PatternRow::new(vec![pat], idx)
                })
                .collect();

            let matrix = PatternMatrix::new(rows, vec![inferred_ty.clone()]);
            let tree = matrix.compile(registry);

            *max_depth = (*max_depth).max(tree.max_depth());

            if !tree.is_exhaustive() {
                *exhaustive = false;
                let ty_label = inferred_ty.as_deref().unwrap_or("<unknown>");
                diagnostics.push(format!(
                    "[{ERR_PAT_NON_EXHAUSTIVE}] fn `{scope}`: non-exhaustive match on `{ty_label}`"
                ));
            }

            let dead_arms = tree.unreachable_arms(arms.len());
            *unreachable_total += dead_arms.len();
            for arm_idx in dead_arms {
                let arm_label = arms
                    .get(arm_idx)
                    .map(|a| format!("{}.{}", a.enum_name, a.variant))
                    .unwrap_or_else(|| format!("arm#{arm_idx}"));
                diagnostics.push(format!(
                    "[{WARN_PAT_REDUNDANT}] fn `{scope}`: unreachable match arm #{arm_idx} (`{arm_label}`)"
                ));
            }

            for arm in arms {
                analyze_expr_matches(
                    scope,
                    &arm.body,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
        Expr::Block(b) => {
            analyze_block_matches(
                scope,
                b,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
    }
}

// ============================================================================
// AST -> MVS-2A NLL CFG Lowering Helpers
// ============================================================================

struct CopyTypeOracle {
    enum_names: BTreeSet<String>,
    records: BTreeMap<String, Vec<Type>>,
    fn_ret_types: BTreeMap<String, Type>,
}

impl CopyTypeOracle {
    fn from_program(program: &Program) -> Self {
        let enum_names = program.enums.iter().map(|e| e.name.clone()).collect();
        let records = program
            .records
            .iter()
            .map(|r| {
                (
                    r.name.clone(),
                    r.fields.iter().map(|f| f.ty.clone()).collect(),
                )
            })
            .collect();
        let mut fn_ret_types = BTreeMap::new();
        for f in &program.functions {
            fn_ret_types.insert(f.name.clone(), f.ret_ty.clone());
        }
        Self {
            enum_names,
            records,
            fn_ret_types,
        }
    }

    fn is_copy(&self, ty: &Type) -> bool {
        let mut visiting = BTreeSet::new();
        self.is_copy_inner(ty, &mut visiting)
    }

    fn is_copy_inner(&self, ty: &Type, visiting: &mut BTreeSet<String>) -> bool {
        match ty {
            Type::Int | Type::Bool => true,
            Type::Named(name) => {
                if self.enum_names.contains(name)
                    || matches!(
                        name.as_str(),
                        "Int"
                            | "Bool"
                            | "Decimal"
                            | "Duration"
                            | "USD"
                            | "Bps"
                            | "EUR"
                            | "GBP"
                            | "Unit"
                            | "Lsn"
                            | "Page"
                            | "Byte"
                            | "Ms"
                            | "Sec"
                            | "Hz"
                            | "MilliDeg"
                            | "Pwm"
                            | "Throttle"
                            | "Token"
                            | "Tick"
                            | "Slot"
                            | "Epoch"
                    )
                {
                    return true;
                }
                if name == "String" {
                    return false;
                }
                if let Some(fields) = self.records.get(name) {
                    if !visiting.insert(name.clone()) {
                        return false;
                    }
                    let all_copy = fields.iter().all(|f| self.is_copy_inner(f, visiting));
                    visiting.remove(name);
                    all_copy
                } else {
                    // Unknown nominal resource/handle type defaults to non-Copy (move semantics).
                    false
                }
            }
            Type::Generic { name, args } => match name.as_str() {
                "Option" | "Result" => args.iter().all(|a| self.is_copy_inner(a, visiting)),
                _ => false,
            },
        }
    }
}

struct AstNllLowerer<'a> {
    cfg: NllCfg,
    oracle: &'a CopyTypeOracle,
    var_is_copy: BTreeMap<String, bool>,
    loan_counter: usize,
}

impl<'a> AstNllLowerer<'a> {
    fn new(func_name: &str, oracle: &'a CopyTypeOracle) -> Self {
        Self {
            cfg: NllCfg::new(func_name),
            oracle,
            var_is_copy: BTreeMap::new(),
            loan_counter: 0,
        }
    }

    fn fresh_loan(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}_{}", self.loan_counter);
        self.loan_counter += 1;
        id
    }

    fn infer_expr_is_copy(&self, expr: &Expr) -> bool {
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::UnaryNeg(_)
            | Expr::UnaryNot(_)
            | Expr::BinOp { .. }
            | Expr::EnumVariant { .. } => true,
            Expr::StrLit(_) => false,
            Expr::Var(name) => self.var_is_copy.get(name).copied().unwrap_or(true),
            Expr::RecordLit { type_name, .. } => {
                self.oracle.is_copy(&Type::Named(type_name.clone()))
            }
            Expr::FieldAccess { .. } => true,
            Expr::If {
                then_expr,
                else_expr,
                ..
            } => self.infer_expr_is_copy(then_expr) && self.infer_expr_is_copy(else_expr),
            Expr::Match { arms, .. } => arms.iter().all(|a| self.infer_expr_is_copy(&a.body)),
            Expr::Block(b) => b.tail.as_deref().is_none_or(|t| self.infer_expr_is_copy(t)),
            Expr::Call { name, .. } => self
                .oracle
                .fn_ret_types
                .get(name)
                .map(|t| self.oracle.is_copy(t))
                .unwrap_or_else(|| {
                    !matches!(
                        name.as_str(),
                        "String::from" | "Vec::new" | "Box::new" | "format" | "make_handle"
                    )
                }),
            Expr::Perform { .. } => true,
        }
    }

    fn lower_block(&mut self, mut cur_bb: usize, block: &Block) -> usize {
        for stmt in &block.stmts {
            cur_bb = self.lower_stmt(cur_bb, stmt);
        }
        if let Some(tail) = &block.tail {
            cur_bb = self.lower_expr(cur_bb, tail, false);
        }
        cur_bb
    }

    fn lower_stmt(&mut self, mut cur_bb: usize, stmt: &Stmt) -> usize {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            }
            | Stmt::Var {
                name, ty, value, ..
            } => {
                cur_bb = self.lower_expr(cur_bb, value, false);
                let is_copy = ty.as_ref().map_or_else(
                    || self.infer_expr_is_copy(value),
                    |t| self.oracle.is_copy(t),
                );
                self.var_is_copy.insert(name.clone(), is_copy);
                self.cfg.push_op(
                    cur_bb,
                    NllOp::Declare {
                        var: name.clone(),
                        is_copy,
                    },
                );
                cur_bb
            }
            Stmt::Assign { name, value, .. } => {
                cur_bb = self.lower_expr(cur_bb, value, false);
                self.cfg
                    .push_op(cur_bb, NllOp::Assign { var: name.clone() });
                cur_bb
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                cur_bb = self.lower_expr(cur_bb, start, true);
                cur_bb = self.lower_expr(cur_bb, end, true);

                let header_bb = self.cfg.new_block();
                let body_bb = self.cfg.new_block();
                let exit_bb = self.cfg.new_block();

                self.cfg.add_edge(cur_bb, header_bb);
                self.cfg.add_edge(header_bb, body_bb);
                self.cfg.add_edge(header_bb, exit_bb);

                self.var_is_copy.insert(var.clone(), true);
                self.cfg.push_op(
                    body_bb,
                    NllOp::Declare {
                        var: var.clone(),
                        is_copy: true,
                    },
                );
                let body_end = self.lower_block(body_bb, body);
                self.cfg.add_edge(body_end, header_bb);
                exit_bb
            }
            Stmt::Return { value, .. } => self.lower_expr(cur_bb, value, false),
            Stmt::Expr { expr, .. } => self.lower_expr(cur_bb, expr, false),
        }
    }

    fn lower_expr(&mut self, mut cur_bb: usize, expr: &Expr, borrow_only: bool) -> usize {
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::EnumVariant { .. } => cur_bb,
            Expr::Var(name) => {
                let is_copy = self.var_is_copy.get(name).copied().unwrap_or(true);
                if borrow_only || is_copy {
                    self.cfg
                        .push_op(cur_bb, NllOp::UseValue { var: name.clone() });
                } else {
                    self.cfg.push_op(cur_bb, NllOp::Move { var: name.clone() });
                }
                cur_bb
            }
            Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => self.lower_expr(cur_bb, inner, true),
            Expr::BinOp { lhs, rhs, .. } => {
                cur_bb = self.lower_expr(cur_bb, lhs, true);
                self.lower_expr(cur_bb, rhs, true)
            }
            Expr::FieldAccess { target, .. } => {
                if let Expr::Var(v) = target.as_ref() {
                    let loan_id = self.fresh_loan("field_shr");
                    self.cfg.push_op(
                        cur_bb,
                        NllOp::SharedBorrow {
                            target: v.clone(),
                            loan_id: loan_id.clone(),
                        },
                    );
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                    cur_bb
                } else {
                    self.lower_expr(cur_bb, target, true)
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                cur_bb = self.lower_expr(cur_bb, cond, true);
                let then_bb = self.cfg.new_block();
                let else_bb = self.cfg.new_block();
                let join_bb = self.cfg.new_block();
                self.cfg.add_edge(cur_bb, then_bb);
                self.cfg.add_edge(cur_bb, else_bb);
                let then_end = self.lower_expr(then_bb, then_expr, borrow_only);
                let else_end = self.lower_expr(else_bb, else_expr, borrow_only);
                self.cfg.add_edge(then_end, join_bb);
                self.cfg.add_edge(else_end, join_bb);
                join_bb
            }
            Expr::Match { scrutinee, arms } => {
                cur_bb = self.lower_expr(cur_bb, scrutinee, true);
                if arms.is_empty() {
                    return cur_bb;
                }
                let join_bb = self.cfg.new_block();
                for arm in arms {
                    let arm_bb = self.cfg.new_block();
                    self.cfg.add_edge(cur_bb, arm_bb);
                    let arm_end = self.lower_expr(arm_bb, &arm.body, borrow_only);
                    self.cfg.add_edge(arm_end, join_bb);
                }
                join_bb
            }
            Expr::Call { name, args } => {
                if (name == "borrow_mut" || name == "mut_ref")
                    && let [Expr::Var(target)] = args.as_slice()
                {
                    let loan_id = self.fresh_loan("call_mut");
                    self.cfg.push_op(
                        cur_bb,
                        NllOp::MutBorrow {
                            target: target.clone(),
                            loan_id: loan_id.clone(),
                        },
                    );
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                    return cur_bb;
                }
                if (name == "borrow" || name == "shr_ref")
                    && let [Expr::Var(target)] = args.as_slice()
                {
                    let loan_id = self.fresh_loan("call_shr");
                    self.cfg.push_op(
                        cur_bb,
                        NllOp::SharedBorrow {
                            target: target.clone(),
                            loan_id: loan_id.clone(),
                        },
                    );
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                    return cur_bb;
                }
                // Check simultaneous borrow arguments inside a single call:
                // loans created for arguments remain live until the call completes.
                let mut arg_loans = Vec::new();
                for arg in args {
                    match arg {
                        Expr::Call {
                            name: inner_name,
                            args: inner_args,
                        } if (inner_name == "borrow_mut" || inner_name == "mut_ref")
                            && matches!(inner_args.as_slice(), [Expr::Var(_)]) =>
                        {
                            if let [Expr::Var(target)] = inner_args.as_slice() {
                                let loan_id = self.fresh_loan("arg_mut");
                                self.cfg.push_op(
                                    cur_bb,
                                    NllOp::MutBorrow {
                                        target: target.clone(),
                                        loan_id: loan_id.clone(),
                                    },
                                );
                                arg_loans.push(loan_id);
                            }
                        }
                        Expr::Call {
                            name: inner_name,
                            args: inner_args,
                        } if (inner_name == "borrow" || inner_name == "shr_ref")
                            && matches!(inner_args.as_slice(), [Expr::Var(_)]) =>
                        {
                            if let [Expr::Var(target)] = inner_args.as_slice() {
                                let loan_id = self.fresh_loan("arg_shr");
                                self.cfg.push_op(
                                    cur_bb,
                                    NllOp::SharedBorrow {
                                        target: target.clone(),
                                        loan_id: loan_id.clone(),
                                    },
                                );
                                arg_loans.push(loan_id);
                            }
                        }
                        _ => {
                            let is_borrowing_call = matches!(
                                name.as_str(),
                                "__index"
                                    | "index"
                                    | "index_get"
                                    | "index_set"
                                    | "get"
                                    | "set"
                                    | "len"
                                    | "contains"
                                    | "is_empty"
                                    | "push"
                            );
                            cur_bb = self.lower_expr(cur_bb, arg, is_borrowing_call);
                        }
                    }
                }
                for loan_id in arg_loans {
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                }
                cur_bb
            }
            Expr::Perform { args, .. } => {
                for arg in args {
                    cur_bb = self.lower_expr(cur_bb, arg, false);
                }
                cur_bb
            }
            Expr::RecordLit { fields, .. } => {
                for (_, val) in fields {
                    cur_bb = self.lower_expr(cur_bb, val, false);
                }
                cur_bb
            }
            Expr::Block(b) => self.lower_block(cur_bb, b),
        }
    }
}

fn lower_fn_to_nll_cfg(func: &FnDecl, oracle: &CopyTypeOracle) -> NllCfg {
    let mut lowerer = AstNllLowerer::new(&func.name, oracle);
    for param in &func.params {
        let is_copy = oracle.is_copy(&param.ty);
        lowerer.var_is_copy.insert(param.name.clone(), is_copy);
        lowerer.cfg.push_op(
            0,
            NllOp::Declare {
                var: param.name.clone(),
                is_copy,
            },
        );
    }
    let _ = lowerer.lower_block(0, &func.body);
    lowerer.cfg
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EnumDecl, MatchArm, Param, RecordDecl, RecordField, Span};

    fn empty_program() -> Program {
        Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: Vec::new(),
        }
    }

    #[test]
    fn maranget_column_heuristic_prefers_needed_minimal_branching_factor() {
        let mut reg = TypeRegistry::with_builtins();
        reg.register_type(
            "Quad",
            vec![
                CtorSig::unit("Q1"),
                CtorSig::unit("Q2"),
                CtorSig::unit("Q3"),
                CtorSig::unit("Q4"),
            ],
        );

        // Col 0 has branching factor 4 (Q1..Q4); Col 1 is Bool (branching factor 2) and needed by row 0.
        let matrix = PatternMatrix::new(
            vec![
                PatternRow::new(vec![Pattern::unit("Q1"), Pattern::unit("true")], 0),
                PatternRow::new(vec![Pattern::unit("Q2"), Pattern::unit("true")], 1),
                PatternRow::new(vec![Pattern::unit("Q3"), Pattern::unit("false")], 2),
                PatternRow::new(vec![Pattern::unit("Q4"), Pattern::unit("false")], 3),
                PatternRow::new(vec![Pattern::wildcard(), Pattern::wildcard()], 4),
            ],
            vec![Some("Quad".to_string()), Some("Bool".to_string())],
        );

        let selected = matrix.select_column(&reg);
        assert_eq!(
            selected, 1,
            "should select Bool column with branching factor 2 over Quad column with branching factor 4"
        );

        let tree = compile_decision_tree(&matrix, &reg);
        assert!(tree.is_exhaustive());
        assert_eq!(tree.max_depth(), 2);
        match tree {
            DecisionTree::Switch {
                scrutinee_col,
                cases,
                default,
            } => {
                assert_eq!(scrutinee_col, 1);
                assert_eq!(cases.len(), 2);
                assert!(default.is_none(), "Bool signature is complete");
            }
            other => panic!("expected Switch on col 1, got {other:?}"),
        }
    }

    #[test]
    fn maranget_column_heuristic_prefers_needed_over_wildcard_first_row() {
        let reg = TypeRegistry::with_builtins();
        // Row 0 has Wildcard in col 0 (not needed) and `true` in col 1 (needed).
        let matrix = PatternMatrix::new(
            vec![
                PatternRow::new(vec![Pattern::wildcard(), Pattern::unit("true")], 0),
                PatternRow::new(vec![Pattern::unit("true"), Pattern::unit("false")], 1),
                PatternRow::new(vec![Pattern::unit("false"), Pattern::unit("false")], 2),
            ],
            vec![Some("Bool".to_string()), Some("Bool".to_string())],
        );

        assert_eq!(matrix.select_column(&reg), 1);
        let tree = matrix.compile(&reg);
        assert!(tree.is_exhaustive());
        assert!(tree.unreachable_arms(3).is_empty());
        assert_eq!(tree.max_depth(), 2);
    }

    #[test]
    fn maranget_specialize_and_default_matrix_nested_constructors() {
        let mut reg = TypeRegistry::with_builtins();
        reg.register_type(
            "OptBool",
            vec![
                CtorSig::unit("None"),
                CtorSig::with_fields("Some", vec![Some("Bool".to_string())]),
            ],
        );

        let matrix = PatternMatrix::new(
            vec![
                PatternRow::new(vec![Pattern::ctor("Some", vec![Pattern::unit("true")])], 0),
                PatternRow::new(vec![Pattern::ctor("Some", vec![Pattern::unit("false")])], 1),
                PatternRow::new(vec![Pattern::wildcard()], 2),
            ],
            vec![Some("OptBool".to_string())],
        );

        let spec_some = matrix.specialize(0, "Some", 1, &[Some("Bool".to_string())]);
        assert_eq!(spec_some.rows.len(), 3);
        assert_eq!(spec_some.rows[0].patterns, vec![Pattern::unit("true")]);
        assert_eq!(spec_some.rows[1].patterns, vec![Pattern::unit("false")]);
        assert_eq!(spec_some.rows[2].patterns, vec![Pattern::wildcard()]);

        let def_mat = matrix.default_matrix(0);
        assert_eq!(def_mat.rows.len(), 1);
        assert_eq!(def_mat.rows[0].arm_idx, 2);

        let tree = matrix.compile(&reg);
        assert!(tree.is_exhaustive());
        assert!(tree.unreachable_arms(3).is_empty());
        assert_eq!(tree.max_depth(), 2);
    }

    #[test]
    fn maranget_detects_non_exhaustive_and_unreachable_arms() {
        let mut reg = TypeRegistry::with_builtins();
        reg.register_type(
            "TxKind",
            vec![
                CtorSig::unit("Transfer"),
                CtorSig::unit("Fee"),
                CtorSig::unit("Refund"),
            ],
        );

        // Missing Refund, duplicate Transfer at arm 1.
        let matrix = PatternMatrix::new(
            vec![
                PatternRow::new(vec![Pattern::unit("Transfer")], 0),
                PatternRow::new(vec![Pattern::unit("Transfer")], 1),
                PatternRow::new(vec![Pattern::unit("Fee")], 2),
            ],
            vec![Some("TxKind".to_string())],
        );

        let tree = matrix.compile(&reg);
        assert!(!tree.is_exhaustive());
        assert_eq!(tree.unreachable_arms(3), vec![1]);
    }

    #[test]
    fn maranget_or_pattern_exhaustiveness() {
        let mut reg = TypeRegistry::with_builtins();
        reg.register_type(
            "Color",
            vec![
                CtorSig::unit("Red"),
                CtorSig::unit("Green"),
                CtorSig::unit("Blue"),
            ],
        );

        let matrix = PatternMatrix::new(
            vec![
                PatternRow::new(
                    vec![Pattern::or(vec![
                        Pattern::unit("Red"),
                        Pattern::unit("Green"),
                    ])],
                    0,
                ),
                PatternRow::new(vec![Pattern::unit("Blue")], 1),
            ],
            vec![Some("Color".to_string())],
        );

        let tree = matrix.compile(&reg);
        assert!(tree.is_exhaustive());
        assert!(tree.unreachable_arms(2).is_empty());
        assert_eq!(tree.max_depth(), 1);
    }

    #[test]
    fn nll_allows_sequential_non_lexical_borrows_and_final_move() {
        let mut cfg = NllCfg::new("nll_sequential_ok");
        cfg.push_op(
            0,
            NllOp::Declare {
                var: "buf".to_string(),
                is_copy: false,
            },
        );
        // Shared borrow used immediately -> released by NLL before MutBorrow.
        cfg.push_op(
            0,
            NllOp::SharedBorrow {
                target: "buf".to_string(),
                loan_id: "L_shr".to_string(),
            },
        );
        cfg.push_op(
            0,
            NllOp::UseLoan {
                loan_id: "L_shr".to_string(),
            },
        );
        // Exclusive mutable borrow used immediately -> released by NLL before Move.
        cfg.push_op(
            0,
            NllOp::MutBorrow {
                target: "buf".to_string(),
                loan_id: "L_mut".to_string(),
            },
        );
        cfg.push_op(
            0,
            NllOp::UseLoan {
                loan_id: "L_mut".to_string(),
            },
        );
        // Final move of owned value.
        cfg.push_op(
            0,
            NllOp::Move {
                var: "buf".to_string(),
            },
        );

        let report = NllAnalyzer::analyze(&cfg);
        assert!(
            report.clean,
            "expected NLL clean, got {:?}",
            report.diagnostics
        );
        assert_eq!(report.exit_states.get("buf"), Some(&OwnershipState::Moved));
    }

    #[test]
    fn nll_detects_move_after_move_and_use_after_move() {
        let mut cfg = NllCfg::new("nll_move_errors");
        cfg.push_op(
            0,
            NllOp::Declare {
                var: "res".to_string(),
                is_copy: false,
            },
        );
        cfg.push_op(
            0,
            NllOp::Move {
                var: "res".to_string(),
            },
        );
        cfg.push_op(
            0,
            NllOp::Move {
                var: "res".to_string(),
            },
        );
        cfg.push_op(
            0,
            NllOp::UseValue {
                var: "res".to_string(),
            },
        );

        let report = NllAnalyzer::analyze(&cfg);
        assert!(!report.clean);
        let kinds: BTreeSet<NllViolationKind> = report.diagnostics.iter().map(|d| d.kind).collect();
        assert!(kinds.contains(&NllViolationKind::MoveAfterMove));
        assert!(kinds.contains(&NllViolationKind::UseAfterMove));
    }

    #[test]
    fn nll_detects_mut_borrow_overlap_across_live_points() {
        let mut cfg = NllCfg::new("nll_overlap");
        cfg.push_op(
            0,
            NllOp::Declare {
                var: "x".to_string(),
                is_copy: false,
            },
        );
        cfg.push_op(
            0,
            NllOp::SharedBorrow {
                target: "x".to_string(),
                loan_id: "L1".to_string(),
            },
        );
        // L1 is still live because it is used AFTER L2 is created!
        cfg.push_op(
            0,
            NllOp::MutBorrow {
                target: "x".to_string(),
                loan_id: "L2".to_string(),
            },
        );
        cfg.push_op(
            0,
            NllOp::UseLoan {
                loan_id: "L1".to_string(),
            },
        );
        cfg.push_op(
            0,
            NllOp::UseLoan {
                loan_id: "L2".to_string(),
            },
        );

        let report = NllAnalyzer::analyze(&cfg);
        assert!(!report.clean);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.kind == NllViolationKind::MutBorrowOverlap),
            "expected MutBorrowOverlap diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn nll_branch_join_and_reinitialization_soundness() {
        // Branch 1 moves `doc`, branch 2 does not -> after join, `doc` is conservatively Moved.
        // Re-assigning `doc` restores `Owned`, so a use after Assign is valid.
        let mut cfg = NllCfg::new("nll_branch_reinit");
        let b_then = cfg.new_block();
        let b_else = cfg.new_block();
        let b_join = cfg.new_block();

        cfg.push_op(
            0,
            NllOp::Declare {
                var: "doc".to_string(),
                is_copy: false,
            },
        );
        cfg.add_edge(0, b_then);
        cfg.add_edge(0, b_else);

        cfg.push_op(
            b_then,
            NllOp::Move {
                var: "doc".to_string(),
            },
        );
        cfg.add_edge(b_then, b_join);
        cfg.add_edge(b_else, b_join);

        // Use before re-init must trigger UseAfterMove.
        cfg.push_op(
            b_join,
            NllOp::UseValue {
                var: "doc".to_string(),
            },
        );
        // Re-init restores Owned.
        cfg.push_op(
            b_join,
            NllOp::Assign {
                var: "doc".to_string(),
            },
        );
        cfg.push_op(
            b_join,
            NllOp::UseValue {
                var: "doc".to_string(),
            },
        );

        let report = NllAnalyzer::analyze(&cfg);
        assert!(!report.clean);
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].kind, NllViolationKind::UseAfterMove);
        assert_eq!(report.exit_states.get("doc"), Some(&OwnershipState::Owned));
    }

    #[test]
    fn program_entry_point_clean_exhaustive_and_nll_clean() {
        let mut prog = empty_program();
        prog.enums.push(EnumDecl {
            name: "TxKind".to_string(),
            variants: vec!["Transfer".to_string(), "Fee".to_string()],
            span: Span::zero(),
        });
        prog.functions.push(FnDecl {
            name: "classify".to_string(),
            type_params: Vec::new(),
            params: vec![Param {
                name: "k".to_string(),
                ty: Type::Named("TxKind".to_string()),
                span: Span::zero(),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::Match {
                    scrutinee: Box::new(Expr::Var("k".to_string())),
                    arms: vec![
                        MatchArm {
                            enum_name: "TxKind".to_string(),
                            variant: "Transfer".to_string(),
                            body: Expr::IntLit(1),
                            span: Span::zero(),
                        },
                        MatchArm {
                            enum_name: "TxKind".to_string(),
                            variant: "Fee".to_string(),
                            body: Expr::IntLit(2),
                            span: Span::zero(),
                        },
                    ],
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        let report = analyze_p1_maranget_and_nll(&prog);
        assert!(report.maranget_exhaustive);
        assert_eq!(report.max_decision_depth, 1);
        assert_eq!(report.unreachable_arms, 0);
        assert!(report.nll_borrow_clean);
        assert!(report.diagnostics.is_empty());
    }

    #[test]
    fn program_entry_point_detects_pattern_and_nll_violations() {
        let mut prog = empty_program();
        prog.enums.push(EnumDecl {
            name: "State".to_string(),
            variants: vec!["Open".to_string(), "Closed".to_string()],
            span: Span::zero(),
        });
        prog.records.push(RecordDecl {
            name: "Buffer".to_string(),
            fields: vec![RecordField {
                name: "items".to_string(),
                ty: Type::Generic {
                    name: "Vec".to_string(),
                    args: vec![Type::Int],
                },
                span: Span::zero(),
            }],
            span: Span::zero(),
        });
        prog.functions.push(FnDecl {
            name: "bad_fn".to_string(),
            type_params: Vec::new(),
            params: vec![
                Param {
                    name: "st".to_string(),
                    ty: Type::Named("State".to_string()),
                    span: Span::zero(),
                },
                Param {
                    name: "buf".to_string(),
                    ty: Type::Named("Buffer".to_string()),
                    span: Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![
                    // Move buf once into b1, then move buf again into b2 -> MoveAfterMove.
                    Stmt::Let {
                        name: "b1".to_string(),
                        ty: Some(Type::Named("Buffer".to_string())),
                        value: Expr::Var("buf".to_string()),
                        span: Span::zero(),
                    },
                    Stmt::Let {
                        name: "b2".to_string(),
                        ty: Some(Type::Named("Buffer".to_string())),
                        value: Expr::Var("buf".to_string()),
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(Expr::Match {
                    scrutinee: Box::new(Expr::Var("st".to_string())),
                    arms: vec![
                        MatchArm {
                            enum_name: "State".to_string(),
                            variant: "Open".to_string(),
                            body: Expr::IntLit(1),
                            span: Span::zero(),
                        },
                        // Duplicate Open arm (unreachable) + missing Closed (non-exhaustive).
                        MatchArm {
                            enum_name: "State".to_string(),
                            variant: "Open".to_string(),
                            body: Expr::IntLit(2),
                            span: Span::zero(),
                        },
                    ],
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        let report = analyze_p1_maranget_and_nll(&prog);
        assert!(!report.maranget_exhaustive);
        assert_eq!(report.max_decision_depth, 1);
        assert_eq!(report.unreachable_arms, 1);
        assert!(!report.nll_borrow_clean);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.contains(ERR_PAT_NON_EXHAUSTIVE))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.contains(WARN_PAT_REDUNDANT))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.contains(ERR_NLL_MOVE_AFTER_MOVE))
        );
    }
}
