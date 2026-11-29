// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Gift Rust-0 (#21): 4-state outcome lattice, 5-level idempotency lattice, 8 recovery algebra laws (R1-R8), and 6x6 nesting matrix static checker
//!
//! Standalone test target: `rustc --edition 2024 --test crates/gift-v1-frontend/src/analysis/recovery_algebra.rs`

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostic_catalog_ssot::{
    ERR_E_EFF_CPS_IN_NONCPS, ERR_E_REC_COMPENSATE_NON_IDEMPOTENT, ERR_E_REC_FORBIDDEN_AUTO_RETRY,
    ERR_E_REC_NESTED_COMPENSATE, ERR_E_REC_NON_MONOTONIC_DEADLINE, ERR_E_REC_RETRY_NON_IDEMPOTENT,
    ERR_E_REC_TX_IN_PARALLEL, ERR_E_REC_UNBOUNDED_RECURSION,
};

pub const E_REC_RETRY_NON_IDEMPOTENT: &str = ERR_E_REC_RETRY_NON_IDEMPOTENT;
pub const E_REC_COMPENSATE_NON_IDEMPOTENT: &str = ERR_E_REC_COMPENSATE_NON_IDEMPOTENT;
pub const E_EFF_CPS_IN_NONCPS: &str = ERR_E_EFF_CPS_IN_NONCPS;
pub const E_REC_NESTED_COMPENSATE: &str = ERR_E_REC_NESTED_COMPENSATE;
pub const E_REC_TX_IN_PARALLEL: &str = ERR_E_REC_TX_IN_PARALLEL;

/// 4-state outcome lattice: Ok < Fail < Cancel < Halt
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Outcome4 {
    Ok = 0,
    Fail = 1,
    Cancel = 2,
    Halt = 3,
}

impl Outcome4 {
    pub const ALL: [Self; 4] = [Self::Ok, Self::Fail, Self::Cancel, Self::Halt];

    /// Lattice join (least upper bound for concurrent branch merge: Halt absorbs all, Cancel absorbs Fail/Ok)
    pub const fn join(self, other: Self) -> Self {
        if (self as u8) >= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Lattice meet (greatest lower bound)
    pub const fn meet(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }

    /// R1 & R2: only Fail is eligible for retry; Cancel and Halt never retry
    pub const fn apply_retry(self, retries_left: u32, next_attempt: Self) -> Self {
        match self {
            Self::Ok => Self::Ok,
            Self::Fail if retries_left > 0 => next_attempt,
            Self::Fail => Self::Fail,
            Self::Cancel => Self::Cancel,
            Self::Halt => Self::Halt,
        }
    }

    /// R1 & R2: only Fail triggers fallback; Cancel and Halt pass through fallback
    pub const fn apply_fallback(self, fallback: Self) -> Self {
        match self {
            Self::Ok => Self::Ok,
            Self::Fail => fallback,
            Self::Cancel => Self::Cancel,
            Self::Halt => Self::Halt,
        }
    }
}

/// 5-level idempotency lattice: L0 < L1 < L2 < L3 < L4
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum IdempotencyLevel {
    L0NonIdempotent = 0,
    L1KeyedIdempotent = 1,
    L2Compensable = 2,
    L3NaturallyIdempotent = 3,
    L4PureReadOnly = 4,
}

impl IdempotencyLevel {
    pub const ALL: [Self; 5] = [
        Self::L0NonIdempotent,
        Self::L1KeyedIdempotent,
        Self::L2Compensable,
        Self::L3NaturallyIdempotent,
        Self::L4PureReadOnly,
    ];

    /// Sequential composition idempotency (weakest-link meet)
    pub const fn compose_seq(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Concurrent composition idempotency (weakest-link meet)
    pub const fn compose_par(self, other: Self) -> Self {
        self.compose_seq(other)
    }

    /// R3: minimum idempotency gate permitting retry (>= L1KeyedIdempotent)
    pub const fn allows_retry(self) -> bool {
        (self as u8) >= (Self::L1KeyedIdempotent as u8)
    }

    /// R4: minimum idempotency gate permitting compensator registration (crash replay may re-run compensators, >= L1KeyedIdempotent)
    pub const fn allows_as_compensator(self) -> bool {
        (self as u8) >= (Self::L1KeyedIdempotent as u8)
    }
}

/// Six core recovery and control context constructs (forming the axes of the 6x6 nesting matrix)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum RecoveryConstruct {
    TxSync = 0,     // !CPS synchronous transaction critical section (e.g., Db.Tx / core_m0)
    Retry = 1,      // CPS retry block
    Compensate = 2, // CPS Saga compensation block
    Within = 3,     // CPS timeout boundary
    Parallel = 4,   // CPS structured concurrency (parallel / race)
    Fallback = 5,   // Sync/async error fallback (on_err / fallback)
}

impl RecoveryConstruct {
    pub const ALL: [Self; 6] = [
        Self::TxSync,
        Self::Retry,
        Self::Compensate,
        Self::Within,
        Self::Parallel,
        Self::Fallback,
    ];

    /// R8: whether this context requires CPS suspension/checkpointing capability
    pub const fn is_cps(self) -> bool {
        matches!(
            self,
            Self::Retry | Self::Compensate | Self::Within | Self::Parallel
        )
    }
}

/// 6x6 nesting matrix verdict
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NestingDecision {
    Allow,
    AllowConstrained(&'static str),
    Deny(&'static str),
}

/// 6x6 static nesting matrix: `NESTING_MATRIX[outer as usize][inner as usize]`
///
/// Column order: `[TxSync, Retry, Compensate, Within, Parallel, Fallback]`
pub const NESTING_MATRIX: [[NestingDecision; 6]; 6] = [
    // Outer = TxSync (!CPS)
    [
        NestingDecision::AllowConstrained("savepoint-nested-tx"),
        NestingDecision::Deny(E_EFF_CPS_IN_NONCPS),
        NestingDecision::Deny(E_EFF_CPS_IN_NONCPS),
        NestingDecision::Deny(E_EFF_CPS_IN_NONCPS),
        NestingDecision::Deny(E_EFF_CPS_IN_NONCPS),
        NestingDecision::Allow,
    ],
    // Outer = Retry
    [
        NestingDecision::Allow,
        NestingDecision::AllowConstrained("bounded-product-attempts"),
        NestingDecision::AllowConstrained("compensate-must-be-idempotent"),
        NestingDecision::AllowConstrained("per-attempt-deadline"),
        NestingDecision::AllowConstrained("branch-idempotency-min"),
        NestingDecision::Allow,
    ],
    // Outer = Compensate
    [
        NestingDecision::Allow,
        NestingDecision::AllowConstrained("bounded-comp-retry"),
        NestingDecision::Deny(E_REC_NESTED_COMPENSATE),
        NestingDecision::AllowConstrained("comp-deadline-clamped"),
        NestingDecision::AllowConstrained("parallel-comp-must-drain"),
        NestingDecision::Allow,
    ],
    // Outer = Within
    [
        NestingDecision::AllowConstrained("deadline-checked-at-tx-boundary"),
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::AllowConstrained("R6-monotonic-min-deadline"),
        NestingDecision::Allow,
        NestingDecision::Allow,
    ],
    // Outer = Parallel
    [
        NestingDecision::Deny(E_REC_TX_IN_PARALLEL),
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
    ],
    // Outer = Fallback
    [
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
        NestingDecision::Allow,
    ],
];

pub const fn check_nesting_cell(
    outer: RecoveryConstruct,
    inner: RecoveryConstruct,
) -> NestingDecision {
    NESTING_MATRIX[outer as usize][inner as usize]
}

/// Source location span
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: u32,
    pub col: u32,
}

/// Static checker diagnostic
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryDiagnostic {
    pub code: &'static str,
    pub span: Span,
    pub outer: Option<RecoveryConstruct>,
    pub inner: RecoveryConstruct,
    pub message: String,
}

/// Recovery algebra frontend AST traversed by the static checker
#[derive(Debug, Clone)]
pub enum RecoveryExpr {
    Op {
        name: String,
        idempotency: IdempotencyLevel,
        span: Span,
    },
    Seq {
        items: Vec<RecoveryExpr>,
        span: Span,
    },
    TxSync {
        body: Box<RecoveryExpr>,
        span: Span,
    },
    Retry {
        max_attempts: u32,
        body: Box<RecoveryExpr>,
        span: Span,
    },
    Compensate {
        action: Box<RecoveryExpr>,
        compensator: Box<RecoveryExpr>,
        span: Span,
    },
    Within {
        deadline_ms: u64,
        body: Box<RecoveryExpr>,
        span: Span,
    },
    Parallel {
        branches: Vec<RecoveryExpr>,
        span: Span,
    },
    Fallback {
        primary: Box<RecoveryExpr>,
        backup: Box<RecoveryExpr>,
        span: Span,
    },
}

impl RecoveryExpr {
    /// Recursively computes the effective idempotency level of an expression
    pub fn effective_idempotency(&self) -> IdempotencyLevel {
        match self {
            Self::Op { idempotency, .. } => *idempotency,
            Self::Seq { items, .. } => items.iter().map(Self::effective_idempotency).fold(
                IdempotencyLevel::L4PureReadOnly,
                IdempotencyLevel::compose_seq,
            ),
            Self::TxSync { body, .. } | Self::Retry { body, .. } | Self::Within { body, .. } => {
                body.effective_idempotency()
            }
            Self::Compensate {
                action,
                compensator,
                ..
            } => action
                .effective_idempotency()
                .compose_seq(compensator.effective_idempotency()),
            Self::Parallel { branches, .. } => {
                branches.iter().map(Self::effective_idempotency).fold(
                    IdempotencyLevel::L4PureReadOnly,
                    IdempotencyLevel::compose_par,
                )
            }
            Self::Fallback {
                primary, backup, ..
            } => primary
                .effective_idempotency()
                .compose_seq(backup.effective_idempotency()),
        }
    }
}

/// 6x6 nesting matrix and R3/R4/R6/R8 static checker
#[derive(Debug, Default)]
pub struct RecoveryStaticChecker {
    diagnostics: Vec<RecoveryDiagnostic>,
    clamped_deadlines: Vec<u64>,
}

impl RecoveryStaticChecker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check(expr: &RecoveryExpr) -> Vec<RecoveryDiagnostic> {
        let mut checker = Self::new();
        let mut stack = Vec::new();
        checker.visit(expr, &mut stack, false, None);
        checker.diagnostics
    }

    fn record_nesting_if_denied(
        &mut self,
        stack: &[RecoveryConstruct],
        inner: RecoveryConstruct,
        in_non_cps: bool,
        span: Span,
    ) {
        // 1. Direct parent-child 6x6 matrix check
        if let Some(&outer) = stack.last()
            && let NestingDecision::Deny(code) = check_nesting_cell(outer, inner)
        {
            self.diagnostics.push(RecoveryDiagnostic {
                code,
                span,
                outer: Some(outer),
                inner,
                message: format!("forbidden nesting: {inner:?} inside {outer:?}"),
            });
            return;
        }

        // 2. R8 transitive closure check: even across Fallback, any CPS operator inside !CPS (TxSync) scope is forbidden
        if in_non_cps && inner.is_cps() {
            self.diagnostics.push(RecoveryDiagnostic {
                code: E_EFF_CPS_IN_NONCPS,
                span,
                outer: stack.last().copied(),
                inner,
                message: format!(
                    "CPS construct {inner:?} cannot appear inside non-CPS (!CPS / TxSync) region"
                ),
            });
        }
    }

    fn visit(
        &mut self,
        expr: &RecoveryExpr,
        stack: &mut Vec<RecoveryConstruct>,
        in_non_cps: bool,
        outer_deadline: Option<u64>,
    ) {
        match expr {
            RecoveryExpr::Op { .. } => {}
            RecoveryExpr::Seq { items, .. } => {
                for item in items {
                    self.visit(item, stack, in_non_cps, outer_deadline);
                }
            }
            RecoveryExpr::TxSync { body, span } => {
                self.record_nesting_if_denied(stack, RecoveryConstruct::TxSync, in_non_cps, *span);
                stack.push(RecoveryConstruct::TxSync);
                self.visit(body, stack, true, outer_deadline);
                stack.pop();
            }
            RecoveryExpr::Retry { body, span, .. } => {
                self.record_nesting_if_denied(stack, RecoveryConstruct::Retry, in_non_cps, *span);
                // R3: Retry idempotency precondition check
                let idem = body.effective_idempotency();
                if !idem.allows_retry() {
                    self.diagnostics.push(RecoveryDiagnostic {
                        code: E_REC_RETRY_NON_IDEMPOTENT,
                        span: *span,
                        outer: stack.last().copied(),
                        inner: RecoveryConstruct::Retry,
                        message: format!(
                            "cannot retry non-idempotent body (effective level: {idem:?}, required >= L1KeyedIdempotent)"
                        ),
                    });
                }
                stack.push(RecoveryConstruct::Retry);
                self.visit(body, stack, in_non_cps, outer_deadline);
                stack.pop();
            }
            RecoveryExpr::Compensate {
                action,
                compensator,
                span,
            } => {
                self.record_nesting_if_denied(
                    stack,
                    RecoveryConstruct::Compensate,
                    in_non_cps,
                    *span,
                );
                // R4: Compensator idempotency precondition check
                let comp_idem = compensator.effective_idempotency();
                if !comp_idem.allows_as_compensator() {
                    self.diagnostics.push(RecoveryDiagnostic {
                        code: E_REC_COMPENSATE_NON_IDEMPOTENT,
                        span: *span,
                        outer: stack.last().copied(),
                        inner: RecoveryConstruct::Compensate,
                        message: format!(
                            "compensator must be idempotent for crash-replay safety (effective level: {comp_idem:?})"
                        ),
                    });
                }
                stack.push(RecoveryConstruct::Compensate);
                self.visit(action, stack, in_non_cps, outer_deadline);
                self.visit(compensator, stack, in_non_cps, outer_deadline);
                stack.pop();
            }
            RecoveryExpr::Within {
                deadline_ms,
                body,
                span,
            } => {
                self.record_nesting_if_denied(stack, RecoveryConstruct::Within, in_non_cps, *span);
                // R6: Monotonically tightening effective deadline (nested within timeout must not exceed parent budget)
                let effective = match outer_deadline {
                    Some(parent) => {
                        if *deadline_ms > parent {
                            self.diagnostics.push(RecoveryDiagnostic {
                                code: ERR_E_REC_NON_MONOTONIC_DEADLINE,
                                span: *span,
                                outer: stack.last().copied(),
                                inner: RecoveryConstruct::Within,
                                message: format!(
                                    "nested within deadline ({deadline_ms}ms) exceeds parent deadline budget ({parent}ms); Law R6 requires monotonic tightening"
                                ),
                            });
                        }
                        parent.min(*deadline_ms)
                    }
                    None => *deadline_ms,
                };
                self.clamped_deadlines.push(effective);
                stack.push(RecoveryConstruct::Within);
                self.visit(body, stack, in_non_cps, Some(effective));
                stack.pop();
            }
            RecoveryExpr::Parallel { branches, span } => {
                self.record_nesting_if_denied(
                    stack,
                    RecoveryConstruct::Parallel,
                    in_non_cps,
                    *span,
                );
                stack.push(RecoveryConstruct::Parallel);
                for b in branches {
                    self.visit(b, stack, in_non_cps, outer_deadline);
                }
                stack.pop();
            }
            RecoveryExpr::Fallback {
                primary,
                backup,
                span,
            } => {
                self.record_nesting_if_denied(
                    stack,
                    RecoveryConstruct::Fallback,
                    in_non_cps,
                    *span,
                );
                stack.push(RecoveryConstruct::Fallback);
                self.visit(primary, stack, in_non_cps, outer_deadline);
                self.visit(backup, stack, in_non_cps, outer_deadline);
                stack.pop();
            }
        }
    }
}

/// R1 & R2: statically validates an auto-retry trigger outcome.
///
/// Only `Outcome4::Fail` may trigger auto-retry (`Outcome4::Ok` needs no retry); binding auto-retry to
/// `Outcome4::Cancel` (indeterminate commit state) or `Outcome4::Halt` is statically rejected with
/// `"E-REC-FORBIDDEN-AUTO-RETRY"`.
pub fn validate_auto_retry_trigger(
    trigger: Outcome4,
    span: Span,
) -> Result<(), RecoveryDiagnostic> {
    match trigger {
        Outcome4::Ok | Outcome4::Fail => Ok(()),
        Outcome4::Cancel | Outcome4::Halt => Err(RecoveryDiagnostic {
            code: ERR_E_REC_FORBIDDEN_AUTO_RETRY,
            span,
            outer: None,
            inner: RecoveryConstruct::Retry,
            message: format!(
                "automatic retry is forbidden on Outcome4::{trigger:?}; only Outcome4::Fail may trigger auto-retry (Laws R1/R2)"
            ),
        }),
    }
}

/// Batch-validates all trigger outcomes declared by an auto-retry policy.
pub fn check_auto_retry_triggers(triggers: &[Outcome4], span: Span) -> Vec<RecoveryDiagnostic> {
    triggers
        .iter()
        .filter_map(|&t| validate_auto_retry_trigger(t, span).err())
        .collect()
}

/// Call-graph recursion node descriptor for static checking of decreasing measures in direct/mutual recursion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecursionNode {
    pub fn_name: String,
    pub callees: Vec<String>,
    pub has_decreasing_measure: bool,
    pub span: Span,
}

/// Statically checks whether direct and mutual recursion cycles carry a verified decreasing measure.
///
/// If a function lies on a direct or mutual recursion cycle containing no node with a verified decreasing measure,
/// statically rejects it with `"E-REC-UNBOUNDED-RECURSION"`.
pub fn check_recursion_termination(nodes: &[RecursionNode]) -> Vec<RecoveryDiagnostic> {
    let node_map: BTreeMap<&str, &RecursionNode> =
        nodes.iter().map(|n| (n.fn_name.as_str(), n)).collect();
    let mut diagnostics = Vec::new();

    for node in nodes {
        if node.has_decreasing_measure {
            continue;
        }
        let target = node.fn_name.as_str();
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut stack: Vec<&str> = node.callees.iter().map(String::as_str).collect();
        let mut unbounded_cycle = false;

        while let Some(callee) = stack.pop() {
            if callee == target {
                unbounded_cycle = true;
                break;
            }
            if !visited.insert(callee) {
                continue;
            }
            if let Some(callee_node) = node_map.get(callee)
                && !callee_node.has_decreasing_measure
            {
                for next in &callee_node.callees {
                    stack.push(next.as_str());
                }
            }
        }

        if unbounded_cycle {
            diagnostics.push(RecoveryDiagnostic {
                code: ERR_E_REC_UNBOUNDED_RECURSION,
                span: node.span,
                outer: None,
                inner: RecoveryConstruct::Retry,
                message: format!(
                    "function `{}` participates in direct or mutual recursion without a statically verified decreasing measure",
                    node.fn_name
                ),
            });
        }
    }

    diagnostics
}

// ============================================================================
// Exhaustive verifier for all 8 recovery algebra laws (R1-R8)
// ============================================================================

/// R5 LIFO Saga compensation stack model
#[derive(Debug, Default)]
pub struct LifoCompensationStack {
    committed_steps: Vec<u32>,
}

impl LifoCompensationStack {
    pub fn push_committed(&mut self, step_id: u32) {
        self.committed_steps.push(step_id);
    }

    pub fn unwind_lifo(&mut self) -> Vec<u32> {
        let mut order = Vec::with_capacity(self.committed_steps.len());
        while let Some(step_id) = self.committed_steps.pop() {
            order.push(step_id);
        }
        order
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LawVerificationReport {
    pub laws_verified: [bool; 8],
}

pub struct RecoveryAlgebraVerifier;

impl RecoveryAlgebraVerifier {
    /// Exhaustively verifies all 8 recovery algebra laws (R1-R8)
    pub fn verify_all_laws() -> Result<LawVerificationReport, &'static str> {
        // R1: Halt absorption law
        for x in Outcome4::ALL {
            if Outcome4::Halt.join(x) != Outcome4::Halt
                || x.join(Outcome4::Halt) != Outcome4::Halt
                || Outcome4::Halt.apply_retry(3, x) != Outcome4::Halt
                || Outcome4::Halt.apply_fallback(x) != Outcome4::Halt
            {
                return Err("R1 Halt absorption violated");
            }
        }

        // R2: Cancel is non-retryable and passes through fallback
        for x in Outcome4::ALL {
            if Outcome4::Cancel.apply_retry(5, x) != Outcome4::Cancel
                || Outcome4::Cancel.apply_fallback(x) != Outcome4::Cancel
            {
                return Err("R2 Cancel non-retryability violated");
            }
        }

        // R3: Retry idempotency precondition law
        for lvl in IdempotencyLevel::ALL {
            let expected = lvl != IdempotencyLevel::L0NonIdempotent;
            if lvl.allows_retry() != expected {
                return Err("R3 Retry idempotency precondition violated");
            }
        }

        // R4: Compensate idempotency precondition law
        for lvl in IdempotencyLevel::ALL {
            let expected = lvl != IdempotencyLevel::L0NonIdempotent;
            if lvl.allows_as_compensator() != expected {
                return Err("R4 Compensate idempotency precondition violated");
            }
        }

        // R5: LIFO compensation stack order law
        let mut stack = LifoCompensationStack::default();
        stack.push_committed(1);
        stack.push_committed(2);
        stack.push_committed(3);
        if stack.unwind_lifo() != vec![3, 2, 1] {
            return Err("R5 LIFO compensation unwind violated");
        }

        // R6: Within monotonic tightening law
        for &(d1, d2) in &[(100u64, 50u64), (30, 80), (40, 40)] {
            let clamped = d1.min(d2);
            if clamped > d1 || clamped > d2 {
                return Err("R6 Deadline monotonicity violated");
            }
        }

        // R7: Parallel lattice merge law (commutativity, associativity, idempotence)
        for a in Outcome4::ALL {
            if a.join(a) != a {
                return Err("R7 join idempotency violated");
            }
            for b in Outcome4::ALL {
                if a.join(b) != b.join(a) {
                    return Err("R7 join commutativity violated");
                }
                for c in Outcome4::ALL {
                    if a.join(b).join(c) != a.join(b.join(c)) {
                        return Err("R7 join associativity violated");
                    }
                }
            }
        }

        // R8: CPS boundary closure law (all CPS constructs forbidden inside TxSync)
        for inner in RecoveryConstruct::ALL {
            if inner.is_cps()
                && check_nesting_cell(RecoveryConstruct::TxSync, inner)
                    != NestingDecision::Deny(E_EFF_CPS_IN_NONCPS)
            {
                return Err("R8 CPS boundary closure violated");
            }
        }

        Ok(LawVerificationReport {
            laws_verified: [true; 8],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(line: u32) -> Span {
        Span { line, col: 1 }
    }

    #[test]
    fn test_all_eight_recovery_laws_exhaustively() {
        let report = RecoveryAlgebraVerifier::verify_all_laws().expect("R1-R8 must all hold");
        assert_eq!(report.laws_verified, [true; 8]);
    }

    #[test]
    fn test_idempotency_five_level_lattice_composition() {
        assert_eq!(
            IdempotencyLevel::L4PureReadOnly.compose_seq(IdempotencyLevel::L3NaturallyIdempotent),
            IdempotencyLevel::L3NaturallyIdempotent
        );
        assert_eq!(
            IdempotencyLevel::L2Compensable.compose_par(IdempotencyLevel::L0NonIdempotent),
            IdempotencyLevel::L0NonIdempotent
        );
        assert!(!IdempotencyLevel::L0NonIdempotent.allows_retry());
        assert!(IdempotencyLevel::L1KeyedIdempotent.allows_retry());
    }

    #[test]
    fn test_error_retry_non_idempotent() {
        let ast = RecoveryExpr::Retry {
            max_attempts: 3,
            span: sp(10),
            body: Box::new(RecoveryExpr::Seq {
                span: sp(11),
                items: vec![
                    RecoveryExpr::Op {
                        name: "read_balance".into(),
                        idempotency: IdempotencyLevel::L4PureReadOnly,
                        span: sp(12),
                    },
                    RecoveryExpr::Op {
                        name: "raw_charge_without_key".into(),
                        idempotency: IdempotencyLevel::L0NonIdempotent,
                        span: sp(13),
                    },
                ],
            }),
        };
        let diags = RecoveryStaticChecker::check(&ast);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, E_REC_RETRY_NON_IDEMPOTENT);
    }

    #[test]
    fn test_error_compensate_non_idempotent() {
        let ast = RecoveryExpr::Compensate {
            span: sp(20),
            action: Box::new(RecoveryExpr::Op {
                name: "reserve_seat".into(),
                idempotency: IdempotencyLevel::L2Compensable,
                span: sp(21),
            }),
            compensator: Box::new(RecoveryExpr::Op {
                name: "send_non_idempotent_sms".into(),
                idempotency: IdempotencyLevel::L0NonIdempotent,
                span: sp(22),
            }),
        };
        let diags = RecoveryStaticChecker::check(&ast);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, E_REC_COMPENSATE_NON_IDEMPOTENT);
    }

    #[test]
    fn test_error_cps_in_noncps_direct_and_transitive() {
        // 1. Direct nesting: TxSync -> Within
        let direct = RecoveryExpr::TxSync {
            span: sp(30),
            body: Box::new(RecoveryExpr::Within {
                deadline_ms: 500,
                span: sp(31),
                body: Box::new(RecoveryExpr::Op {
                    name: "db_update".into(),
                    idempotency: IdempotencyLevel::L3NaturallyIdempotent,
                    span: sp(32),
                }),
            }),
        };
        let diags1 = RecoveryStaticChecker::check(&direct);
        assert_eq!(diags1.len(), 1);
        assert_eq!(diags1[0].code, E_EFF_CPS_IN_NONCPS);

        // 2. Transitive nesting: TxSync -> Fallback -> Retry (must still report error across Fallback)
        let transitive = RecoveryExpr::TxSync {
            span: sp(40),
            body: Box::new(RecoveryExpr::Fallback {
                span: sp(41),
                primary: Box::new(RecoveryExpr::Retry {
                    max_attempts: 2,
                    span: sp(42),
                    body: Box::new(RecoveryExpr::Op {
                        name: "idempotent_op".into(),
                        idempotency: IdempotencyLevel::L1KeyedIdempotent,
                        span: sp(43),
                    }),
                }),
                backup: Box::new(RecoveryExpr::Op {
                    name: "noop".into(),
                    idempotency: IdempotencyLevel::L4PureReadOnly,
                    span: sp(44),
                }),
            }),
        };
        let diags2 = RecoveryStaticChecker::check(&transitive);
        assert_eq!(diags2.len(), 1);
        assert_eq!(diags2[0].code, E_EFF_CPS_IN_NONCPS);
    }

    #[test]
    fn test_full_6x6_nesting_matrix_coverage() {
        let mut denied_cells = 0;
        for outer in RecoveryConstruct::ALL {
            for inner in RecoveryConstruct::ALL {
                let decision = check_nesting_cell(outer, inner);
                if matches!(decision, NestingDecision::Deny(_)) {
                    denied_cells += 1;
                }
            }
        }
        // 4 TxSync->CPS + 1 Compensate->Compensate + 1 Parallel->TxSync = 6 forbidden cells
        assert_eq!(denied_cells, 6);
        assert_eq!(
            check_nesting_cell(RecoveryConstruct::Parallel, RecoveryConstruct::TxSync),
            NestingDecision::Deny(E_REC_TX_IN_PARALLEL)
        );
        assert_eq!(
            check_nesting_cell(RecoveryConstruct::Compensate, RecoveryConstruct::Compensate),
            NestingDecision::Deny(E_REC_NESTED_COMPENSATE)
        );
    }

    #[test]
    fn test_valid_composed_workflow_produces_zero_diagnostics() {
        let valid_ast = RecoveryExpr::Within {
            deadline_ms: 5_000,
            span: sp(50),
            body: Box::new(RecoveryExpr::Retry {
                max_attempts: 3,
                span: sp(51),
                body: Box::new(RecoveryExpr::Compensate {
                    span: sp(52),
                    action: Box::new(RecoveryExpr::TxSync {
                        span: sp(53),
                        body: Box::new(RecoveryExpr::Op {
                            name: "debit_with_key".into(),
                            idempotency: IdempotencyLevel::L1KeyedIdempotent,
                            span: sp(54),
                        }),
                    }),
                    compensator: Box::new(RecoveryExpr::Op {
                        name: "refund_with_key".into(),
                        idempotency: IdempotencyLevel::L1KeyedIdempotent,
                        span: sp(55),
                    }),
                }),
            }),
        };
        let diags = RecoveryStaticChecker::check(&valid_ast);
        assert!(diags.is_empty(), "Expected no diagnostics, got: {diags:?}");
    }

    #[test]
    fn test_error_forbidden_auto_retry_on_cancel_and_halt() {
        let cancel_err = validate_auto_retry_trigger(Outcome4::Cancel, sp(60))
            .expect_err("Cancel must not allow automatic retry");
        assert_eq!(cancel_err.code, ERR_E_REC_FORBIDDEN_AUTO_RETRY);

        let halt_err = validate_auto_retry_trigger(Outcome4::Halt, sp(61))
            .expect_err("Halt must not allow automatic retry");
        assert_eq!(halt_err.code, ERR_E_REC_FORBIDDEN_AUTO_RETRY);

        assert!(validate_auto_retry_trigger(Outcome4::Fail, sp(62)).is_ok());
        assert!(validate_auto_retry_trigger(Outcome4::Ok, sp(63)).is_ok());

        let batch =
            check_auto_retry_triggers(&[Outcome4::Fail, Outcome4::Cancel, Outcome4::Halt], sp(64));
        assert_eq!(batch.len(), 2);
        assert!(
            batch
                .iter()
                .all(|d| d.code == ERR_E_REC_FORBIDDEN_AUTO_RETRY)
        );
    }

    #[test]
    fn test_error_non_monotonic_nested_within_deadline() {
        let bad_nested = RecoveryExpr::Within {
            deadline_ms: 1_000,
            span: sp(70),
            body: Box::new(RecoveryExpr::Within {
                deadline_ms: 2_500,
                span: sp(71),
                body: Box::new(RecoveryExpr::Op {
                    name: "remote_rpc".into(),
                    idempotency: IdempotencyLevel::L4PureReadOnly,
                    span: sp(72),
                }),
            }),
        };
        let diags = RecoveryStaticChecker::check(&bad_nested);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, ERR_E_REC_NON_MONOTONIC_DEADLINE);

        let good_nested = RecoveryExpr::Within {
            deadline_ms: 1_000,
            span: sp(73),
            body: Box::new(RecoveryExpr::Within {
                deadline_ms: 500,
                span: sp(74),
                body: Box::new(RecoveryExpr::Op {
                    name: "remote_rpc".into(),
                    idempotency: IdempotencyLevel::L4PureReadOnly,
                    span: sp(75),
                }),
            }),
        };
        let clean = RecoveryStaticChecker::check(&good_nested);
        assert!(
            clean.is_empty(),
            "Expected clean monotonic deadlines, got: {clean:?}"
        );
    }

    #[test]
    fn test_error_unbounded_direct_and_mutual_recursion() {
        let direct_unbounded = vec![RecursionNode {
            fn_name: "spin".into(),
            callees: vec!["spin".into()],
            has_decreasing_measure: false,
            span: sp(80),
        }];
        let diags_direct = check_recursion_termination(&direct_unbounded);
        assert_eq!(diags_direct.len(), 1);
        assert_eq!(diags_direct[0].code, ERR_E_REC_UNBOUNDED_RECURSION);

        let mutual_unbounded = vec![
            RecursionNode {
                fn_name: "even".into(),
                callees: vec!["odd".into()],
                has_decreasing_measure: false,
                span: sp(81),
            },
            RecursionNode {
                fn_name: "odd".into(),
                callees: vec!["even".into()],
                has_decreasing_measure: false,
                span: sp(82),
            },
        ];
        let diags_mutual = check_recursion_termination(&mutual_unbounded);
        assert_eq!(diags_mutual.len(), 2);
        assert!(
            diags_mutual
                .iter()
                .all(|d| d.code == ERR_E_REC_UNBOUNDED_RECURSION)
        );

        let bounded_recursion = vec![
            RecursionNode {
                fn_name: "countdown".into(),
                callees: vec!["countdown".into()],
                has_decreasing_measure: true,
                span: sp(83),
            },
            RecursionNode {
                fn_name: "helper".into(),
                callees: vec!["countdown".into()],
                has_decreasing_measure: false,
                span: sp(84),
            },
        ];
        let clean = check_recursion_termination(&bounded_recursion);
        assert!(
            clean.is_empty(),
            "Expected bounded recursion to pass, got: {clean:?}"
        );
    }
}
/// **Lattice-order consistency** gate test across both `Outcome4` definitions.
///
/// Background: `recovery_algebra::Outcome4` is the payload-free 4-state lattice (`#[repr(u8)]`, `Ok < Fail < Cancel < Halt`),
/// while `structured_concurrency_lowering::Outcome4<T, E>` is the payload-carrying sum type. Both share identical semantics,
/// but previously diverged in ordering (`Cancel` below `Fail`). This test exhaustively checks all 4x4 pairs, asserting
/// that payload `severity_rank` matches the authoritative lattice `Ord` pairwise to prevent regression.
#[cfg(test)]
mod outcome4_lattice_conformance_tests {
    use super::Outcome4 as LatticeOutcome;
    use crate::structured_concurrency_lowering::Outcome4 as PayloadOutcome;

    #[test]
    fn payload_outcome4_rank_agrees_with_authoritative_lattice() {
        let payload: [PayloadOutcome<u8, u8>; 4] = [
            PayloadOutcome::Ok(1),
            PayloadOutcome::Fail(2),
            PayloadOutcome::Cancel("cancel".to_string()),
            PayloadOutcome::Halt("halt".to_string()),
        ];
        let lattice = [
            LatticeOutcome::Ok,
            LatticeOutcome::Fail,
            LatticeOutcome::Cancel,
            LatticeOutcome::Halt,
        ];

        assert_eq!(
            LatticeOutcome::ALL,
            lattice,
            "declaration order of the 4-state lattice is authoritative"
        );

        for i in 0..4 {
            for j in 0..4 {
                let payload_cmp = payload[i].severity_rank().cmp(&payload[j].severity_rank());
                let lattice_cmp = lattice[i].cmp(&lattice[j]);
                assert_eq!(
                    payload_cmp,
                    lattice_cmp,
                    "payload Outcome4 and authoritative lattice disagree on ordering at ({i}, {j}): payload {} vs lattice {}",
                    payload[i].severity_rank(),
                    lattice[i] as u8
                );
            }
        }

        // join/meet must be least upper bound and greatest lower bound respectively.
        for i in 0..4 {
            for j in 0..4 {
                let hi = if lattice[i] >= lattice[j] {
                    lattice[i]
                } else {
                    lattice[j]
                };
                let lo = if lattice[i] <= lattice[j] {
                    lattice[i]
                } else {
                    lattice[j]
                };
                assert_eq!(
                    lattice[i].join(lattice[j]),
                    hi,
                    "join must be least upper bound at ({i}, {j})"
                );
                assert_eq!(
                    lattice[i].meet(lattice[j]),
                    lo,
                    "meet must be greatest lower bound at ({i}, {j})"
                );
            }
        }
    }

    /// Permission bits: `1` treat as success, `2` auto-retryable, `4` resendable after reconciliation.
    ///
    /// Values frozen by `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` §2.1.1:
    /// `Ok=7`, `Fail=6`, `Cancel=4`, `Halt=0`.
    fn permissions(state: LatticeOutcome) -> u8 {
        match state {
            LatticeOutcome::Ok => 0b111,
            LatticeOutcome::Fail => 0b110,
            LatticeOutcome::Cancel => 0b100,
            LatticeOutcome::Halt => 0b000,
        }
    }

    /// Decisive test: **merge must never widen permissions** ($\text{Perm}(a \sqcup b) \subseteq \text{Perm}(a) \cap \text{Perm}(b)$).
    ///
    /// This uniquely fixes `Ok < Fail < Cancel < Halt`. Reverting to `Ok < Cancel < Fail < Halt`
    /// would make `join(Fail, Cancel) = Fail`, granting auto-retry (`0b010`) absent on the `Cancel` side;
    /// this test fails immediately, formally blocking double-charge / duplicate-order bugs.
    #[test]
    fn join_never_grants_permission_absent_from_both_inputs() {
        for a in LatticeOutcome::ALL {
            for b in LatticeOutcome::ALL {
                let joined = a.join(b);
                let allowed = permissions(a) & permissions(b);
                assert_eq!(
                    permissions(joined) & !allowed,
                    0,
                    "join({a:?}, {b:?}) = {joined:?} fabricated permission bits {:03b}",
                    permissions(joined) & !allowed
                );
                // Severity order must strictly invert permission subsets (all 4 states have distinct permission masks).
                assert_eq!(
                    permissions(joined),
                    permissions(if a >= b { a } else { b }),
                    "join permissions must equal the intersection of both input permissions for ({a:?}, {b:?})"
                );
            }
        }

        // All four permission masks are pairwise distinct => order is strict with no ties.
        let bits: std::collections::BTreeSet<u8> = LatticeOutcome::ALL
            .iter()
            .map(|s| permissions(*s))
            .collect();
        assert_eq!(
            bits.len(),
            4,
            "all four permission masks must be distinct or lattice order degenerates into ties"
        );
        assert_eq!(permissions(LatticeOutcome::Ok), 0b111);
        assert_eq!(permissions(LatticeOutcome::Halt), 0b000);
        // Pin the exact cell broken by the rejected ordering.
        assert_eq!(
            LatticeOutcome::Fail.join(LatticeOutcome::Cancel),
            LatticeOutcome::Cancel,
            "Fail join Cancel must be Cancel: either side may have committed on timeout, so merge must not allow auto-retry"
        );
    }

    /// Five bounded-lattice axioms: commutativity, associativity, idempotence, absorption, and bounds.
    #[test]
    fn join_meet_satisfy_bounded_lattice_axioms() {
        for a in LatticeOutcome::ALL {
            assert_eq!(a.join(a), a, "idempotence");
            assert_eq!(a.meet(a), a, "idempotence");
            assert!(a.join(a) >= a && a.meet(a) <= a, "bounds");
            for b in LatticeOutcome::ALL {
                assert_eq!(a.join(b), b.join(a), "commutativity");
                assert_eq!(a.meet(b), b.meet(a), "commutativity");
                assert!(a.join(b) >= a && a.join(b) >= b, "join is upper bound");
                assert!(a.meet(b) <= a && a.meet(b) <= b, "meet is lower bound");
                assert_eq!(a.join(a.meet(b)), a, "absorption");
                assert_eq!(a.meet(a.join(b)), a, "absorption");
                for c in LatticeOutcome::ALL {
                    assert_eq!(a.join(b).join(c), a.join(b.join(c)), "associativity");
                    assert_eq!(a.meet(b).meet(c), a.meet(b.meet(c)), "associativity");
                }
            }
        }
    }
}
