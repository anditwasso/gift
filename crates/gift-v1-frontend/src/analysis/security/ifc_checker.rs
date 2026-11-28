// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Mode 3 IFC/TINI Static Information Flow Checker for Gift v1.
//!
//! 1:1 Rust mirror of the Lean 4 `Gift07` (Volpano-Smith-Irvine TINI
//! noninterference) and `Gift13` (constant-time `CtSelect` secret-independent
//! dataflow) formalizations.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Rejects explicit `High -> Low` flows (`E-IFC-EXPLICIT-LEAK`)
//!
//!   Rejects implicit flows to `Low` targets under `pc == High` (`E-IFC-IMPLICIT-LEAK`)
//!
//!   Allows branchless `CtSelect` writes to `High` targets cleanly

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code for an explicit `High -> Low` information flow violation.
pub const ERR_IFC_EXPLICIT_LEAK: &str = "E-IFC-EXPLICIT-LEAK";

/// Error code for an implicit flow writing to a `Low` variable under `pc == High`.
pub const ERR_IFC_IMPLICIT_LEAK: &str = "E-IFC-IMPLICIT-LEAK";

/// Error code for referencing an undeclared target variable in the security environment.
pub const ERR_IFC_UNBOUND_VAR: &str = "E-IFC-UNBOUND-VAR";

/// Two-point security lattice (`Low < High`), matching Lean 4 `Gift07.SecLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FrontendSecLevel {
    Low,
    High,
}

/// Compatibility alias preserving `ifc_checker::SecLevel` without colliding
/// with `gift_security::SecLevel`.
pub type SecLevel = FrontendSecLevel;

impl FrontendSecLevel {
    /// Least upper bound (`⊔`) in the `{Low, High}` security lattice.
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Low, Self::Low) => Self::Low,
            _ => Self::High,
        }
    }

    /// Greatest lower bound (`⊓`) in the `{Low, High}` security lattice.
    pub const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::High, Self::High) => Self::High,
            _ => Self::Low,
        }
    }

    /// Partial order (`⊑`) in the `{Low, High}` security lattice:
    /// `Low <= Low`, `Low <= High`, `High <= High`, and `!(High <= Low)`.
    pub const fn leq(self, other: Self) -> bool {
        !matches!((self, other), (Self::High, Self::Low))
    }

    /// Returns `true` if the security level is `High`.
    pub const fn is_high(self) -> bool {
        matches!(self, Self::High)
    }

    /// Returns `true` if the security level is `Low`.
    pub const fn is_low(self) -> bool {
        matches!(self, Self::Low)
    }
}

impl fmt::Display for FrontendSecLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Low => f.write_str("Low"),
            Self::High => f.write_str("High"),
        }
    }
}

/// Abstract statement language for Mode 3 IFC/TINI checking, matching Lean 4
/// `Gift07` (`Assign`, `If`) and `Gift13` (`CtSelect`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrontendIfcStmt {
    /// Direct assignment `target := expr` where `expr` has static level `expr_level`.
    Assign {
        target: String,
        expr_level: SecLevel,
    },
    /// Structured branch `if cond then then_body else else_body` raising `pc`
    /// to `pc.join(cond_level)` inside both branches.
    If {
        cond_level: SecLevel,
        then_body: Vec<IfcStmt>,
        else_body: Vec<IfcStmt>,
    },
    /// Branchless constant-time select `target := ct_select(cond, val)` (`Gift13`).
    /// Does not branch on `cond`; the resulting value carries `cond_level.join(val_level)`.
    CtSelect {
        target: String,
        cond_level: SecLevel,
        val_level: SecLevel,
    },
}

/// Compatibility alias preserving `ifc_checker::IfcStmt` without colliding
/// with `gift_security::p1_ifc_ct_guard::IfcStmt`.
pub type IfcStmt = FrontendIfcStmt;

/// Deterministic diagnostic emitted when an IFC/TINI violation is detected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IfcDiag {
    pub code: String,
    pub message: String,
    pub target: Option<String>,
}

impl IfcDiag {
    /// Constructs a new `IfcDiag` with the given error code, message, and optional target variable.
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        target: Option<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            target,
        }
    }

    fn explicit_leak(target: &str, expr_level: SecLevel, target_level: SecLevel) -> Self {
        Self::new(
            ERR_IFC_EXPLICIT_LEAK,
            format!(
                "explicit information flow leak: cannot assign {expr_level} value to {target_level} variable `{target}`"
            ),
            Some(target.to_string()),
        )
    }

    fn implicit_leak(target: &str, pc: SecLevel, target_level: SecLevel) -> Self {
        Self::new(
            ERR_IFC_IMPLICIT_LEAK,
            format!(
                "implicit information flow leak: cannot assign to {target_level} variable `{target}` under {pc} program counter"
            ),
            Some(target.to_string()),
        )
    }

    fn unbound_var(target: &str) -> Self {
        Self::new(
            ERR_IFC_UNBOUND_VAR,
            format!("undeclared variable `{target}` in IFC security environment"),
            Some(target.to_string()),
        )
    }
}

impl fmt::Display for IfcDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for IfcDiag {}

/// Checks a single `IfcStmt` against security environment `env` under program
/// counter level `pc`.
pub fn check_ifc_stmt(
    env: &BTreeMap<String, SecLevel>,
    pc: SecLevel,
    stmt: &IfcStmt,
) -> Result<(), IfcDiag> {
    match stmt {
        IfcStmt::Assign { target, expr_level } => {
            let target_level = env
                .get(target)
                .copied()
                .ok_or_else(|| IfcDiag::unbound_var(target))?;

            if !pc.leq(target_level) {
                return Err(IfcDiag::implicit_leak(target, pc, target_level));
            }
            if !expr_level.leq(target_level) {
                return Err(IfcDiag::explicit_leak(target, *expr_level, target_level));
            }
            Ok(())
        }
        IfcStmt::If {
            cond_level,
            then_body,
            else_body,
        } => {
            let branch_pc = pc.join(*cond_level);
            check_ifc_stmts(env, branch_pc, then_body)?;
            check_ifc_stmts(env, branch_pc, else_body)?;
            Ok(())
        }
        IfcStmt::CtSelect {
            target,
            cond_level,
            val_level,
        } => {
            let target_level = env
                .get(target)
                .copied()
                .ok_or_else(|| IfcDiag::unbound_var(target))?;

            let eff_level = cond_level.join(*val_level);
            if !pc.leq(target_level) {
                return Err(IfcDiag::implicit_leak(target, pc, target_level));
            }
            if !eff_level.leq(target_level) {
                return Err(IfcDiag::explicit_leak(target, eff_level, target_level));
            }
            Ok(())
        }
    }
}

/// Statically verifies a sequence of `IfcStmt`s under security environment `env`
/// and program counter level `pc` (Mode 3 IFC/TINI soundness check).
///
///
///   Rejects explicit `High -> Low` assignments with `E-IFC-EXPLICIT-LEAK`.
///
///   Rejects assignments to `Low` targets under `pc == High` with `E-IFC-IMPLICIT-LEAK`.
///
///   Allows branchless `CtSelect` writing to `High` targets cleanly.
pub fn check_ifc_stmts(
    env: &BTreeMap<String, SecLevel>,
    pc: SecLevel,
    stmts: &[IfcStmt],
) -> Result<(), IfcDiag> {
    for stmt in stmts {
        check_ifc_stmt(env, pc, stmt)?;
    }
    Ok(())
}

/// Deterministically collects all target variable names written by `stmts`.
pub fn collect_written_vars(stmts: &[IfcStmt]) -> BTreeSet<String> {
    let mut written = BTreeSet::new();
    collect_written_vars_into(stmts, &mut written);
    written
}

fn collect_written_vars_into(stmts: &[IfcStmt], out: &mut BTreeSet<String>) {
    for stmt in stmts {
        match stmt {
            IfcStmt::Assign { target, .. } | IfcStmt::CtSelect { target, .. } => {
                if !out.contains(target.as_str()) {
                    out.insert(target.clone());
                }
            }
            IfcStmt::If {
                then_body,
                else_body,
                ..
            } => {
                collect_written_vars_into(then_body, out);
                collect_written_vars_into(else_body, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_env() -> BTreeMap<String, SecLevel> {
        let mut env = BTreeMap::new();
        env.insert("pub_out".to_string(), SecLevel::Low);
        env.insert("secret_acc".to_string(), SecLevel::High);
        env
    }

    #[test]
    fn lattice_join_and_leq_laws() {
        assert_eq!(SecLevel::Low.join(SecLevel::Low), SecLevel::Low);
        assert_eq!(SecLevel::Low.join(SecLevel::High), SecLevel::High);
        assert_eq!(SecLevel::High.join(SecLevel::Low), SecLevel::High);
        assert_eq!(SecLevel::High.join(SecLevel::High), SecLevel::High);

        assert!(SecLevel::Low.leq(SecLevel::Low));
        assert!(SecLevel::Low.leq(SecLevel::High));
        assert!(SecLevel::High.leq(SecLevel::High));
        assert!(!SecLevel::High.leq(SecLevel::Low));
    }

    #[test]
    fn rejects_explicit_high_to_low_leak() {
        let env = sample_env();
        let stmts = vec![IfcStmt::Assign {
            target: "pub_out".to_string(),
            expr_level: SecLevel::High,
        }];
        let err = check_ifc_stmts(&env, SecLevel::Low, &stmts).unwrap_err();
        assert_eq!(err.code, ERR_IFC_EXPLICIT_LEAK);
        assert_eq!(err.target.as_deref(), Some("pub_out"));
    }

    #[test]
    fn rejects_implicit_leak_under_high_pc() {
        let env = sample_env();
        let stmts = vec![IfcStmt::If {
            cond_level: SecLevel::High,
            then_body: vec![IfcStmt::Assign {
                target: "pub_out".to_string(),
                expr_level: SecLevel::Low,
            }],
            else_body: vec![],
        }];
        let err = check_ifc_stmts(&env, SecLevel::Low, &stmts).unwrap_err();
        assert_eq!(err.code, ERR_IFC_IMPLICIT_LEAK);
        assert_eq!(err.target.as_deref(), Some("pub_out"));
    }

    #[test]
    fn rejects_implicit_leak_in_else_branch() {
        let env = sample_env();
        let stmts = vec![IfcStmt::If {
            cond_level: SecLevel::High,
            then_body: vec![IfcStmt::Assign {
                target: "secret_acc".to_string(),
                expr_level: SecLevel::Low,
            }],
            else_body: vec![IfcStmt::Assign {
                target: "pub_out".to_string(),
                expr_level: SecLevel::Low,
            }],
        }];
        let err = check_ifc_stmts(&env, SecLevel::Low, &stmts).unwrap_err();
        assert_eq!(err.code, ERR_IFC_IMPLICIT_LEAK);
    }

    #[test]
    fn allows_ct_select_into_high_target_cleanly() {
        let env = sample_env();
        let stmts = vec![
            IfcStmt::CtSelect {
                target: "secret_acc".to_string(),
                cond_level: SecLevel::High,
                val_level: SecLevel::High,
            },
            IfcStmt::CtSelect {
                target: "secret_acc".to_string(),
                cond_level: SecLevel::High,
                val_level: SecLevel::Low,
            },
            IfcStmt::Assign {
                target: "pub_out".to_string(),
                expr_level: SecLevel::Low,
            },
        ];
        assert!(check_ifc_stmts(&env, SecLevel::Low, &stmts).is_ok());
        assert!(check_ifc_stmts(&env, SecLevel::High, &stmts[..2]).is_ok());
    }

    #[test]
    fn rejects_ct_select_secret_into_low_target() {
        let env = sample_env();
        let stmts = vec![IfcStmt::CtSelect {
            target: "pub_out".to_string(),
            cond_level: SecLevel::High,
            val_level: SecLevel::Low,
        }];
        let err = check_ifc_stmts(&env, SecLevel::Low, &stmts).unwrap_err();
        assert_eq!(err.code, ERR_IFC_EXPLICIT_LEAK);
    }

    #[test]
    fn rejects_unbound_target_variable() {
        let env = sample_env();
        let stmts = vec![IfcStmt::Assign {
            target: "missing_var".to_string(),
            expr_level: SecLevel::Low,
        }];
        let err = check_ifc_stmts(&env, SecLevel::Low, &stmts).unwrap_err();
        assert_eq!(err.code, ERR_IFC_UNBOUND_VAR);
    }
}
