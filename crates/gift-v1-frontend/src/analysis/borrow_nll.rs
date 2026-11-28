// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! MVS-2A Non-Lexical Lifetimes (NLL) Borrow & Aliasing Disjointness Static Checker.
//!
//! Direct 1:1 Rust realization of Lean 4 `Gift03_Mvs2aOwnershipPerceus.lean`
//! (Sections 1 & 2: `Perm`, `Compatible`, `BorrowState`, `NoDataRace`, `CanBorrow`,
//! `borrow_preserves_disjointness`, `release_preserves_disjointness`, and
//! `nll_steps_preserves_disjointness`).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` state (zero `HashMap` / `HashSet`)
//!
//!   Zero floating-point types or operations
//!
//!   Enforces `E-MEM-USE-AFTER-MOVE` and `E-MEM-ALIAS-CONFLICT`

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Diagnostic Codes
// ============================================================================

/// Error code emitted on `MoveUse`, `Read`, `Write`, or `Borrow*` of a moved variable.
pub const E_MEM_USE_AFTER_MOVE: &str = "E-MEM-USE-AFTER-MOVE";

/// Error code emitted when an operation violates MVS-2A aliasing disjointness (`NoDataRace`).
pub const E_MEM_ALIAS_CONFLICT: &str = "E-MEM-ALIAS-CONFLICT";

/// Error code emitted when referencing a variable that has not been declared.
pub const E_MEM_UNDECLARED_VAR: &str = "E-MEM-UNDECLARED-VAR";

/// Error code emitted when ending a loan that is not currently active.
pub const E_MEM_UNKNOWN_LOAN: &str = "E-MEM-UNKNOWN-LOAN";

// ============================================================================
// Permission Algebra & Operations (1:1 with Gift03_Mvs2aOwnershipPerceus.lean)
// ============================================================================

/// Per-variable MVS-2A ownership and NLL borrow state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Perm {
    /// Exclusive ownership with zero active loans.
    Owned,
    /// Ownership has been moved out; all subsequent uses are rejected.
    Moved,
    /// One or more concurrent shared (`&`) loans are active.
    ShrBorrowed(usize),
    /// A single exclusive mutable (`&mut`) loan is active.
    MutBorrowed,
}

/// Kind of an active NLL loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LoanKind {
    Shared,
    Mutable,
}

/// Active NLL loan binding a loan identifier to its target variable and kind.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ActiveLoan {
    pub target: String,
    pub kind: LoanKind,
}

/// Static MVS-2A borrow-checker operation stream element.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BorrowOp {
    /// Declare (or re-initialize when unborrowed) a variable with `Perm::Owned`.
    Declare(String),
    /// Move ownership out of a variable (`Owned -> Moved`).
    MoveUse(String),
    /// Acquire a shared NLL borrow (`&target`) tracked under `loan`.
    BorrowShr { target: String, loan: String },
    /// Acquire an exclusive mutable NLL borrow (`&mut target`) tracked under `loan`.
    BorrowMut { target: String, loan: String },
    /// Release an active NLL loan, restoring compatibility on its target variable.
    EndLoan(String),
    /// Read a variable (or active loan).
    Read(String),
    /// Write to a variable (or active mutable loan).
    Write(String),
}

/// Deterministic static diagnostic emitted by the MVS-2A NLL borrow checker.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BorrowDiag {
    pub code: String,
    pub message: String,
    pub op_index: usize,
    pub variable: String,
}

impl BorrowDiag {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        op_index: usize,
        variable: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            op_index,
            variable: variable.into(),
        }
    }
}

impl fmt::Display for BorrowDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (op #{}, var `{}`)",
            self.code, self.message, self.op_index, self.variable
        )
    }
}

impl std::error::Error for BorrowDiag {}

// ============================================================================
// MVS-2A NLL Borrow Checker State Machine
// ============================================================================

/// Stateful MVS-2A NLL borrow and aliasing disjointness checker.
///
/// Maintains the `NoDataRace` invariant from `Gift03_Mvs2aOwnershipPerceus.lean`:
///
///   At most one active `Mutable` loan per target variable, never coexisting with `Shared` loans.
///
///   Any number of concurrent `Shared` loans may coexist on the same target variable.
///
///   Releasing all active loans via `EndLoan` transitions the target back to `Perm::Owned`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mvs2aBorrowChecker {
    perms: BTreeMap<String, Perm>,
    active_loans: BTreeMap<String, ActiveLoan>,
    target_loans: BTreeMap<String, BTreeSet<String>>,
}

impl Mvs2aBorrowChecker {
    /// Creates an empty borrow state (mirrors `BorrowState.empty`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current permission state of `var`, if declared.
    pub fn perm(&self, var: &str) -> Option<Perm> {
        self.perms.get(var).copied()
    }

    /// Returns the active loan metadata for `loan`, if currently live.
    pub fn active_loan(&self, loan: &str) -> Option<&ActiveLoan> {
        self.active_loans.get(loan)
    }

    /// Returns the deterministic set of active loan identifiers currently borrowing `target`.
    pub fn loans_for_target(&self, target: &str) -> Option<&BTreeSet<String>> {
        self.target_loans.get(target)
    }

    /// Checks the Lean 4 `Gift03::NoDataRace` structural invariant across all tracked variables.
    pub fn no_data_race_invariant(&self) -> bool {
        for (var, perm) in &self.perms {
            let loans = self.target_loans.get(var);
            let loan_count = loans.map_or(0, BTreeSet::len);
            match *perm {
                Perm::Owned | Perm::Moved => {
                    if loan_count != 0 {
                        return false;
                    }
                }
                Perm::ShrBorrowed(n) => {
                    if n == 0 || loan_count != n {
                        return false;
                    }
                    if let Some(set) = loans {
                        for loan_id in set {
                            match self.active_loans.get(loan_id) {
                                Some(info)
                                    if info.target == *var && info.kind == LoanKind::Shared => {}
                                _ => return false,
                            }
                        }
                    }
                }
                Perm::MutBorrowed => {
                    if loan_count != 1 {
                        return false;
                    }
                    if let Some(set) = loans {
                        for loan_id in set {
                            match self.active_loans.get(loan_id) {
                                Some(info)
                                    if info.target == *var && info.kind == LoanKind::Mutable => {}
                                _ => return false,
                            }
                        }
                    }
                }
            }
        }
        true
    }

    /// Executes a single `BorrowOp` transition, preserving `NoDataRace` or returning a `BorrowDiag`.
    pub fn step(&mut self, op_index: usize, op: &BorrowOp) -> Result<(), BorrowDiag> {
        match op {
            BorrowOp::Declare(var) => {
                if let Some(existing) = self.perms.get(var).copied() {
                    match existing {
                        Perm::ShrBorrowed(n @ 1..) => {
                            return Err(BorrowDiag::new(
                                E_MEM_ALIAS_CONFLICT,
                                format!(
                                    "cannot redeclare `{var}` while {n} shared borrow(s) remain active"
                                ),
                                op_index,
                                var.clone(),
                            ));
                        }
                        Perm::MutBorrowed => {
                            return Err(BorrowDiag::new(
                                E_MEM_ALIAS_CONFLICT,
                                format!(
                                    "cannot redeclare `{var}` while an exclusive mutable borrow is active"
                                ),
                                op_index,
                                var.clone(),
                            ));
                        }
                        Perm::Owned | Perm::Moved | Perm::ShrBorrowed(0) => {}
                    }
                }
                self.perms.insert(var.clone(), Perm::Owned);
                self.target_loans.entry(var.clone()).or_default();
                Ok(())
            }

            BorrowOp::MoveUse(var) => {
                let perm = self.require_declared(var, op_index)?;
                match perm {
                    Perm::Owned | Perm::ShrBorrowed(0) => {
                        self.perms.insert(var.clone(), Perm::Moved);
                        Ok(())
                    }
                    Perm::Moved => Err(BorrowDiag::new(
                        E_MEM_USE_AFTER_MOVE,
                        format!("use of moved variable `{var}` in MoveUse"),
                        op_index,
                        var.clone(),
                    )),
                    Perm::ShrBorrowed(n) => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!("cannot move `{var}` while {n} shared borrow(s) are active"),
                        op_index,
                        var.clone(),
                    )),
                    Perm::MutBorrowed => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!("cannot move `{var}` while a mutable borrow is active"),
                        op_index,
                        var.clone(),
                    )),
                }
            }

            BorrowOp::BorrowShr { target, loan } => {
                if self.active_loans.contains_key(loan) {
                    return Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!("loan `{loan}` is already active"),
                        op_index,
                        loan.clone(),
                    ));
                }
                let perm = self.require_declared(target, op_index)?;
                match perm {
                    Perm::Moved => Err(BorrowDiag::new(
                        E_MEM_USE_AFTER_MOVE,
                        format!(
                            "cannot create shared borrow `{loan}` of moved variable `{target}`"
                        ),
                        op_index,
                        target.clone(),
                    )),
                    Perm::MutBorrowed => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!(
                            "cannot create shared borrow `{loan}` of `{target}` while a mutable borrow is active"
                        ),
                        op_index,
                        target.clone(),
                    )),
                    Perm::Owned => {
                        self.perms.insert(target.clone(), Perm::ShrBorrowed(1));
                        self.active_loans.insert(
                            loan.clone(),
                            ActiveLoan {
                                target: target.clone(),
                                kind: LoanKind::Shared,
                            },
                        );
                        self.target_loans
                            .entry(target.clone())
                            .or_default()
                            .insert(loan.clone());
                        Ok(())
                    }
                    Perm::ShrBorrowed(n) => {
                        let next = n.checked_add(1).ok_or_else(|| {
                            BorrowDiag::new(
                                E_MEM_ALIAS_CONFLICT,
                                format!("shared borrow counter overflow for `{target}`"),
                                op_index,
                                target.clone(),
                            )
                        })?;
                        self.perms.insert(target.clone(), Perm::ShrBorrowed(next));
                        self.active_loans.insert(
                            loan.clone(),
                            ActiveLoan {
                                target: target.clone(),
                                kind: LoanKind::Shared,
                            },
                        );
                        self.target_loans
                            .entry(target.clone())
                            .or_default()
                            .insert(loan.clone());
                        Ok(())
                    }
                }
            }

            BorrowOp::BorrowMut { target, loan } => {
                if self.active_loans.contains_key(loan) {
                    return Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!("loan `{loan}` is already active"),
                        op_index,
                        loan.clone(),
                    ));
                }
                let perm = self.require_declared(target, op_index)?;
                match perm {
                    Perm::Moved => Err(BorrowDiag::new(
                        E_MEM_USE_AFTER_MOVE,
                        format!(
                            "cannot create mutable borrow `{loan}` of moved variable `{target}`"
                        ),
                        op_index,
                        target.clone(),
                    )),
                    Perm::ShrBorrowed(n @ 1..) => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!(
                            "cannot create mutable borrow `{loan}` of `{target}` while {n} shared borrow(s) are active"
                        ),
                        op_index,
                        target.clone(),
                    )),
                    Perm::MutBorrowed => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!(
                            "cannot create mutable borrow `{loan}` of `{target}` while another mutable borrow is active"
                        ),
                        op_index,
                        target.clone(),
                    )),
                    Perm::Owned | Perm::ShrBorrowed(0) => {
                        self.perms.insert(target.clone(), Perm::MutBorrowed);
                        self.active_loans.insert(
                            loan.clone(),
                            ActiveLoan {
                                target: target.clone(),
                                kind: LoanKind::Mutable,
                            },
                        );
                        self.target_loans
                            .entry(target.clone())
                            .or_default()
                            .insert(loan.clone());
                        Ok(())
                    }
                }
            }

            BorrowOp::EndLoan(loan) => {
                let info = self.active_loans.remove(loan).ok_or_else(|| {
                    BorrowDiag::new(
                        E_MEM_UNKNOWN_LOAN,
                        format!("cannot end unknown or already-released loan `{loan}`"),
                        op_index,
                        loan.clone(),
                    )
                })?;

                if let Some(loans) = self.target_loans.get_mut(&info.target) {
                    loans.remove(loan);
                }

                let current = self.perms.get(&info.target).copied().ok_or_else(|| {
                    BorrowDiag::new(
                        E_MEM_UNDECLARED_VAR,
                        format!(
                            "internal invariant failure: target `{}` missing for loan `{loan}`",
                            info.target
                        ),
                        op_index,
                        info.target.clone(),
                    )
                })?;

                let next = match (info.kind, current) {
                    (LoanKind::Mutable, Perm::MutBorrowed) => Perm::Owned,
                    (LoanKind::Shared, Perm::ShrBorrowed(n)) => {
                        if n <= 1 {
                            Perm::Owned
                        } else {
                            Perm::ShrBorrowed(n - 1)
                        }
                    }
                    _ => {
                        return Err(BorrowDiag::new(
                            E_MEM_ALIAS_CONFLICT,
                            format!(
                                "loan `{loan}` release inconsistent with target `{}` state {:?}",
                                info.target, current
                            ),
                            op_index,
                            info.target,
                        ));
                    }
                };
                self.perms.insert(info.target, next);
                Ok(())
            }

            BorrowOp::Read(var) => {
                if self.active_loans.contains_key(var) {
                    return Ok(());
                }
                let perm = self.require_declared(var, op_index)?;
                match perm {
                    Perm::Owned | Perm::ShrBorrowed(_) => Ok(()),
                    Perm::Moved => Err(BorrowDiag::new(
                        E_MEM_USE_AFTER_MOVE,
                        format!("cannot read moved variable `{var}`"),
                        op_index,
                        var.clone(),
                    )),
                    Perm::MutBorrowed => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!("cannot read `{var}` while an exclusive mutable borrow is active"),
                        op_index,
                        var.clone(),
                    )),
                }
            }

            BorrowOp::Write(var) => {
                if let Some(loan) = self.active_loans.get(var) {
                    return match loan.kind {
                        LoanKind::Mutable => Ok(()),
                        LoanKind::Shared => Err(BorrowDiag::new(
                            E_MEM_ALIAS_CONFLICT,
                            format!("cannot write through shared borrow `{var}`"),
                            op_index,
                            var.clone(),
                        )),
                    };
                }
                let perm = self.require_declared(var, op_index)?;
                match perm {
                    Perm::Owned | Perm::ShrBorrowed(0) => Ok(()),
                    Perm::Moved => Err(BorrowDiag::new(
                        E_MEM_USE_AFTER_MOVE,
                        format!("cannot write to moved variable `{var}`"),
                        op_index,
                        var.clone(),
                    )),
                    Perm::ShrBorrowed(n) => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!("cannot write to `{var}` while {n} shared borrow(s) are active"),
                        op_index,
                        var.clone(),
                    )),
                    Perm::MutBorrowed => Err(BorrowDiag::new(
                        E_MEM_ALIAS_CONFLICT,
                        format!(
                            "cannot write directly to `{var}` while an exclusive mutable borrow is active"
                        ),
                        op_index,
                        var.clone(),
                    )),
                }
            }
        }
    }

    /// Checks a complete slice of `BorrowOp`s sequentially.
    pub fn check_ops(&mut self, ops: &[BorrowOp]) -> Result<(), BorrowDiag> {
        for (idx, op) in ops.iter().enumerate() {
            self.step(idx, op)?;
        }
        Ok(())
    }

    fn require_declared(&self, var: &str, op_index: usize) -> Result<Perm, BorrowDiag> {
        self.perms.get(var).copied().ok_or_else(|| {
            BorrowDiag::new(
                E_MEM_UNDECLARED_VAR,
                format!("variable `{var}` is not declared"),
                op_index,
                var.to_string(),
            )
        })
    }
}

/// Top-level MVS-2A NLL borrow and aliasing disjointness static checker entry point.
///
/// Verifies that `ops` obeys:
///
///   No use-after-move (`E-MEM-USE-AFTER-MOVE`).
///
///   Aliasing disjointness / `NoDataRace` (`E-MEM-ALIAS-CONFLICT`):
///
///   Concurrent `BorrowShr` loans are permitted.
///
///   `BorrowMut` is exclusive against both `ShrBorrowed(>0)` and `MutBorrowed`.
///
///   `BorrowShr` is rejected while `MutBorrowed` is active.
///
///   NLL loan release (`EndLoan`) cleanly restores `Perm::Owned` once all loans end.
pub fn check_mvs2a_borrows(ops: &[BorrowOp]) -> Result<(), BorrowDiag> {
    let mut checker = Mvs2aBorrowChecker::new();
    checker.check_ops(ops)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_concurrent_shared_borrows_and_mut_after_nll_release() {
        let ops = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r2".into(),
            },
            BorrowOp::Read("x".into()),
            BorrowOp::Read("r1".into()),
            BorrowOp::Read("r2".into()),
            BorrowOp::EndLoan("r1".into()),
            BorrowOp::EndLoan("r2".into()),
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
            BorrowOp::Write("m1".into()),
            BorrowOp::EndLoan("m1".into()),
            BorrowOp::Write("x".into()),
            BorrowOp::MoveUse("x".into()),
        ];

        let mut checker = Mvs2aBorrowChecker::new();
        for (i, op) in ops.iter().enumerate() {
            checker.step(i, op).expect("valid MVS-2A NLL trace");
            assert!(checker.no_data_race_invariant());
        }
        assert_eq!(checker.perm("x"), Some(Perm::Moved));
        assert!(check_mvs2a_borrows(&ops).is_ok());
    }

    #[test]
    fn rejects_use_after_move_across_all_ops() {
        let base = vec![BorrowOp::Declare("x".into()), BorrowOp::MoveUse("x".into())];

        let bad_ops = vec![
            BorrowOp::MoveUse("x".into()),
            BorrowOp::Read("x".into()),
            BorrowOp::Write("x".into()),
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
        ];

        for bad in bad_ops {
            let mut ops = base.clone();
            ops.push(bad);
            let err = check_mvs2a_borrows(&ops).expect_err("must reject use-after-move");
            assert_eq!(err.code, E_MEM_USE_AFTER_MOVE);
            assert_eq!(err.op_index, 2);
        }
    }

    #[test]
    fn rejects_mut_borrow_when_shr_active() {
        let ops = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
        ];
        let err = check_mvs2a_borrows(&ops).expect_err("must reject mut while shr active");
        assert_eq!(err.code, E_MEM_ALIAS_CONFLICT);
        assert_eq!(err.op_index, 2);
    }

    #[test]
    fn rejects_mut_borrow_when_mut_active() {
        let ops = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m2".into(),
            },
        ];
        let err = check_mvs2a_borrows(&ops).expect_err("must reject second mut borrow");
        assert_eq!(err.code, E_MEM_ALIAS_CONFLICT);
        assert_eq!(err.op_index, 2);
    }

    #[test]
    fn rejects_shr_borrow_when_mut_active() {
        let ops = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
        ];
        let err = check_mvs2a_borrows(&ops).expect_err("must reject shr while mut active");
        assert_eq!(err.code, E_MEM_ALIAS_CONFLICT);
        assert_eq!(err.op_index, 2);
    }

    #[test]
    fn rejects_mut_borrow_when_only_one_of_two_shr_loans_ended() {
        let ops = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r2".into(),
            },
            BorrowOp::EndLoan("r1".into()),
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
        ];
        let err = check_mvs2a_borrows(&ops).expect_err("r2 is still active");
        assert_eq!(err.code, E_MEM_ALIAS_CONFLICT);
        assert_eq!(err.op_index, 4);
    }

    #[test]
    fn rejects_owner_read_and_write_under_conflicting_borrows() {
        let read_under_mut = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowMut {
                target: "x".into(),
                loan: "m1".into(),
            },
            BorrowOp::Read("x".into()),
        ];
        assert_eq!(
            check_mvs2a_borrows(&read_under_mut).unwrap_err().code,
            E_MEM_ALIAS_CONFLICT
        );

        let write_under_shr = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
            BorrowOp::Write("x".into()),
        ];
        assert_eq!(
            check_mvs2a_borrows(&write_under_shr).unwrap_err().code,
            E_MEM_ALIAS_CONFLICT
        );

        let write_through_shr_loan = vec![
            BorrowOp::Declare("x".into()),
            BorrowOp::BorrowShr {
                target: "x".into(),
                loan: "r1".into(),
            },
            BorrowOp::Write("r1".into()),
        ];
        assert_eq!(
            check_mvs2a_borrows(&write_through_shr_loan)
                .unwrap_err()
                .code,
            E_MEM_ALIAS_CONFLICT
        );
    }
}
