//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{
    ERR_NLL_ASSIGN_WHILE_BORROWED, ERR_NLL_MOVE_AFTER_MOVE, ERR_NLL_MOVE_WHILE_BORROWED,
    ERR_NLL_MUT_BORROW_OVERLAP, ERR_NLL_USE_AFTER_MOVE,
};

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

