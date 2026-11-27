// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Information-Flow Control (IFC) Two-Dimensional Product Taint Lattice and
//! Constant-Time Side-Channel Static Guard (`IfcCtAnalyzer`).
//!
//! Enforces three non-negotiable static security invariants over the 2D product
//! lattice `(Confidentiality: Public | Secret, Integrity: Verified | Untrusted)`:
//! 1. `E-SEC-SECRET-LEAK`: `Secret` confidentiality MUST NOT flow into logs,
//!    traces, error messages, or public outputs (explicitly or via implicit control flow).
//! 2. `E-SEC-TIMING-BRANCH`: `Secret` confidentiality MUST NOT be used as a `when`,
//!    `match`, or loop condition, nor as an array index (constant-time side-channel defense).
//! 3. `E-SEC-UNTRUSTED-SINK`: `Untrusted` integrity MUST NOT flow into Zone A
//!    invariants, arithmetic operations, or storage/network sinks without explicit
//!    `verify_*` sanitization — even when joined with `Secret`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Diagnostic code for `Secret<T>` flowing into logs, traces, error text, or public output.
pub const CODE_SECRET_LEAK: &str = "E-SEC-SECRET-LEAK";

/// Diagnostic code for `Secret<T>` used in `when`/`match`/loop condition or array index.
pub const CODE_TIMING_BRANCH: &str = "E-SEC-TIMING-BRANCH";

/// Diagnostic code for unsanitized `Untrusted<T>` flowing into Zone A, arithmetic, storage, or network sinks.
pub const CODE_UNTRUSTED_SINK: &str = "E-SEC-UNTRUSTED-SINK";

/// Confidentiality lattice axis: `Public <= Secret`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidentiality {
    Public,
    Secret,
}

impl Confidentiality {
    /// Monotone confidentiality flow partial order (`self <= target`).
    #[inline]
    #[must_use]
    pub const fn flows_to(self, target: Self) -> bool {
        match (self, target) {
            (Self::Public, _) | (Self::Secret, Self::Secret) => true,
            (Self::Secret, Self::Public) => false,
        }
    }

    /// Least upper bound (`a ⊔ b`) on the confidentiality axis.
    #[inline]
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Public, Self::Public) => Self::Public,
            _ => Self::Secret,
        }
    }

    /// Greatest lower bound (`a ⊓ b`) on the confidentiality axis.
    #[inline]
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Secret, Self::Secret) => Self::Secret,
            _ => Self::Public,
        }
    }
}

/// Integrity (taint) lattice axis: `Verified <= Untrusted`.
///
/// Endorsed/clean values (`Verified`) may flow into tainted contexts (`Untrusted`),
/// while `Untrusted` values MUST NOT flow into `Verified` sinks without explicit
/// `verify_*` sanitization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Integrity {
    Verified,
    Untrusted,
}

impl Integrity {
    /// Monotone taint-flow partial order (`self <= target`).
    #[inline]
    #[must_use]
    pub const fn flows_to(self, target: Self) -> bool {
        match (self, target) {
            (Self::Verified, _) | (Self::Untrusted, Self::Untrusted) => true,
            (Self::Untrusted, Self::Verified) => false,
        }
    }

    /// Least upper bound (`a ⊔ b`) on the integrity axis.
    #[inline]
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Verified, Self::Verified) => Self::Verified,
            _ => Self::Untrusted,
        }
    }

    /// Greatest lower bound (`a ⊓ b`) on the integrity axis.
    #[inline]
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Untrusted, Self::Untrusted) => Self::Untrusted,
            _ => Self::Verified,
        }
    }
}

/// Two-dimensional product security lattice for static IFC and taint analysis:
/// `(Confidentiality: Public | Secret, Integrity: Verified | Untrusted)`.
///
/// Partial order (`flows_to`):
/// `(c1, i1) <= (c2, i2)` iff `c1 <= c2` AND `i1 <= i2`.
///
/// `SECRET` (`(Secret, Verified)`) and `UNTRUSTED` (`(Public, Untrusted)`) are
/// incomparable, and `SECRET.join(UNTRUSTED) == SECRET_UNTRUSTED` (`(Secret, Untrusted)`),
/// preserving BOTH `is_secret() == true` AND `is_untrusted() == true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SecurityLabel {
    pub confidentiality: Confidentiality,
    pub integrity: Integrity,
}

impl SecurityLabel {
    /// Clean, non-secret baseline label `(Public, Verified)`.
    pub const PUBLIC: Self = Self::new(Confidentiality::Public, Integrity::Verified);
    /// Clean, non-secret endorsed label `(Public, Verified)`.
    pub const VERIFIED: Self = Self::new(Confidentiality::Public, Integrity::Verified);
    /// Tainted, non-secret label `(Public, Untrusted)`.
    pub const UNTRUSTED: Self = Self::new(Confidentiality::Public, Integrity::Untrusted);
    /// Clean, high-confidentiality label `(Secret, Verified)`.
    pub const SECRET: Self = Self::new(Confidentiality::Secret, Integrity::Verified);
    /// Both high-confidentiality AND tainted `(Secret, Untrusted)` — top of the 2D lattice.
    pub const SECRET_UNTRUSTED: Self = Self::new(Confidentiality::Secret, Integrity::Untrusted);

    /// Constructs a 2D product lattice label from explicit confidentiality and integrity axes.
    #[must_use]
    pub const fn new(confidentiality: Confidentiality, integrity: Integrity) -> Self {
        Self {
            confidentiality,
            integrity,
        }
    }

    /// Component-wise monotone information-flow partial order (`self <= target`).
    #[inline]
    #[must_use]
    pub const fn flows_to(self, target: Self) -> bool {
        self.confidentiality.flows_to(target.confidentiality)
            && self.integrity.flows_to(target.integrity)
    }

    /// Component-wise least upper bound (`a ⊔ b`) in the 2D product lattice.
    ///
    /// Preserves both secrecy and untrusted taint independently:
    /// `SECRET.join(UNTRUSTED)` yields `SECRET_UNTRUSTED` (`is_secret() && is_untrusted()`).
    #[inline]
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        Self {
            confidentiality: self.confidentiality.join(other.confidentiality),
            integrity: self.integrity.join(other.integrity),
        }
    }

    /// Component-wise greatest lower bound (`a ⊓ b`) in the 2D product lattice.
    #[inline]
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        Self {
            confidentiality: self.confidentiality.meet(other.confidentiality),
            integrity: self.integrity.meet(other.integrity),
        }
    }

    /// Returns `true` if confidentiality is `Secret` (`SECRET` or `SECRET_UNTRUSTED`).
    #[inline]
    #[must_use]
    pub const fn is_secret(self) -> bool {
        matches!(self.confidentiality, Confidentiality::Secret)
    }

    /// Returns `true` if integrity is `Untrusted` (`UNTRUSTED` or `SECRET_UNTRUSTED`).
    #[inline]
    #[must_use]
    pub const fn is_untrusted(self) -> bool {
        matches!(self.integrity, Integrity::Untrusted)
    }

    /// Returns `true` if the label is both non-secret and clean (`(Public, Verified)`).
    #[inline]
    #[must_use]
    pub const fn is_clean(self) -> bool {
        !self.is_secret() && !self.is_untrusted()
    }

    /// Canonical label name for diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match (self.confidentiality, self.integrity) {
            (Confidentiality::Public, Integrity::Verified) => "Public/Verified",
            (Confidentiality::Public, Integrity::Untrusted) => "Untrusted",
            (Confidentiality::Secret, Integrity::Verified) => "Secret",
            (Confidentiality::Secret, Integrity::Untrusted) => "Secret+Untrusted",
        }
    }
}

impl PartialOrd for SecurityLabel {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self == other {
            Some(Ordering::Equal)
        } else if self.flows_to(*other) {
            Some(Ordering::Less)
        } else if other.flows_to(*self) {
            Some(Ordering::Greater)
        } else {
            None
        }
    }
}

impl fmt::Display for SecurityLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Source location attached to IR nodes and emitted diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SourceSpan {
    pub line: u32,
    pub col: u32,
}

impl SourceSpan {
    /// Creates a new source span.
    #[must_use]
    pub const fn new(line: u32, col: u32) -> Self {
        Self { line, col }
    }
}

/// Classification of the three static IFC and constant-time security violations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfcCtViolationKind {
    /// `E-SEC-SECRET-LEAK`: `Secret<T>` flowing to log, trace, error text, or public output.
    SecretLeak,
    /// `E-SEC-TIMING-BRANCH`: `Secret<T>` used as `when`/`match`/loop condition or array index.
    TimingBranch,
    /// `E-SEC-UNTRUSTED-SINK`: `Untrusted<T>` flowing to Zone A, arithmetic, storage, or network sink.
    UntrustedSink,
}

impl IfcCtViolationKind {
    /// Returns the canonical diagnostic code for this violation kind.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::SecretLeak => CODE_SECRET_LEAK,
            Self::TimingBranch => CODE_TIMING_BRANCH,
            Self::UntrustedSink => CODE_UNTRUSTED_SINK,
        }
    }
}

/// Deterministic diagnostic emitted by [`IfcCtAnalyzer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfcCtDiagnostic {
    pub code: &'static str,
    pub kind: IfcCtViolationKind,
    pub span: SourceSpan,
    pub symbol: String,
    pub label: SecurityLabel,
    pub context: String,
    pub message: String,
}

impl fmt::Display for IfcCtDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {}:{}: {} (symbol='{}', label={}, context={})",
            self.code,
            self.span.line,
            self.span.col,
            self.message,
            self.symbol,
            self.label,
            self.context
        )
    }
}

/// Sensitive or observable sink categories checked by [`IfcCtAnalyzer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkKind {
    /// Structured or text application log sink.
    Log,
    /// Distributed tracing / telemetry span sink.
    Trace,
    /// Error message or diagnostic text sink.
    ErrorText,
    /// Public HTTP/CLI/API response output sink.
    PublicOutput,
    /// Zone A core state invariant or contract assertion.
    ZoneAInvariant,
    /// Checked or core arithmetic operation.
    Arithmetic,
    /// Persistent database / ledger storage sink.
    Storage,
    /// Outbound network / RPC sink.
    Network,
}

impl SinkKind {
    /// Returns `true` if `Secret<T>` is strictly forbidden from flowing into this sink.
    #[inline]
    #[must_use]
    pub const fn forbids_secret(self) -> bool {
        matches!(
            self,
            Self::Log
                | Self::Trace
                | Self::ErrorText
                | Self::PublicOutput
                | Self::Storage
                | Self::Network
        )
    }

    /// Returns `true` if unsanitized `Untrusted<T>` is strictly forbidden from flowing into this sink.
    #[inline]
    #[must_use]
    pub const fn forbids_untrusted(self) -> bool {
        matches!(
            self,
            Self::ZoneAInvariant | Self::Arithmetic | Self::Storage | Self::Network
        )
    }

    /// Canonical sink name for diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Log => "log",
            Self::Trace => "trace",
            Self::ErrorText => "error_text",
            Self::PublicOutput => "public_output",
            Self::ZoneAInvariant => "zone_a_invariant",
            Self::Arithmetic => "arithmetic",
            Self::Storage => "storage",
            Self::Network => "network",
        }
    }
}

/// Control-flow or memory-indexing site subject to constant-time side-channel checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchKind {
    /// Gift `when` conditional branch.
    When,
    /// Gift `match` pattern dispatch.
    Match,
    /// Loop guard / termination condition.
    Loop,
    /// Array or slice indexing expression.
    ArrayIndex,
}

impl BranchKind {
    /// Canonical branch/indexing site name for diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::When => "when",
            Self::Match => "match",
            Self::Loop => "loop",
            Self::ArrayIndex => "array_index",
        }
    }
}

/// Expression IR evaluated by [`IfcCtAnalyzer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfcExpr {
    /// Constant literal with an explicit security label.
    Literal(SecurityLabel),
    /// Named variable bound in the analyzer environment.
    Var(String),
    /// Unary operation preserving operand label.
    Unary {
        op: String,
        operand: Box<IfcExpr>,
    },
    /// Binary operation propagating the 2D lattice join of operands.
    /// Arithmetic operators additionally reject unsanitized `Untrusted` operands.
    Binary {
        op: String,
        left: Box<IfcExpr>,
        right: Box<IfcExpr>,
        span: SourceSpan,
    },
    /// Array indexing expression (`array[index]`); rejects `Secret` index with `E-SEC-TIMING-BRANCH`.
    ArrayIndex {
        array: Box<IfcExpr>,
        index: Box<IfcExpr>,
        span: SourceSpan,
    },
    /// Explicit sanitization gate call (must begin with `verify_` to endorse `Untrusted` -> `Verified`).
    /// Never declassifies `Secret`.
    SanitizeCall {
        verifier: String,
        arg: Box<IfcExpr>,
        span: SourceSpan,
    },
    /// Constant-time branchless select (`ct_select(cond, on_true, on_false)`).
    /// Permitted on `Secret` conditions without emitting `E-SEC-TIMING-BRANCH`.
    CtSelect {
        cond: Box<IfcExpr>,
        on_true: Box<IfcExpr>,
        on_false: Box<IfcExpr>,
    },
    /// Constant-time equality/comparison (`ct_eq(left, right)`).
    /// Permitted on `Secret` operands; preserves `Secret` label on result.
    CtCompare {
        left: Box<IfcExpr>,
        right: Box<IfcExpr>,
    },
    /// General function call; calls starting with `verify_` endorse `Untrusted` integrity
    /// to `Verified` while preserving `Secret` confidentiality.
    Call {
        callee: String,
        args: Vec<IfcExpr>,
        span: SourceSpan,
    },
}

/// Statement IR checked by [`IfcCtAnalyzer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfcStmt {
    /// Immutable or local binding (`let name [: declared] = value`).
    Let {
        name: String,
        declared: Option<SecurityLabel>,
        value: IfcExpr,
        span: SourceSpan,
    },
    /// Assignment to an existing variable (`name = value`).
    Assign {
        name: String,
        value: IfcExpr,
        span: SourceSpan,
    },
    /// Gift `when` branch; rejects `Secret` condition with `E-SEC-TIMING-BRANCH`.
    When {
        cond: IfcExpr,
        then_body: Vec<IfcStmt>,
        else_body: Vec<IfcStmt>,
        span: SourceSpan,
    },
    /// Gift `match` dispatch; rejects `Secret` scrutinee with `E-SEC-TIMING-BRANCH`.
    Match {
        scrutinee: IfcExpr,
        arms: Vec<Vec<IfcStmt>>,
        span: SourceSpan,
    },
    /// Loop statement; rejects `Secret` condition with `E-SEC-TIMING-BRANCH`.
    Loop {
        cond: IfcExpr,
        body: Vec<IfcStmt>,
        span: SourceSpan,
    },
    /// Flow of an expression into a classified sink.
    EmitSink {
        sink: SinkKind,
        expr: IfcExpr,
        span: SourceSpan,
    },
    /// Function return checked against a declared return security label.
    Return {
        expr: IfcExpr,
        declared_return: SecurityLabel,
        span: SourceSpan,
    },
    /// Standalone expression statement (checked for timing index and untrusted arithmetic violations).
    ExprStmt {
        expr: IfcExpr,
        span: SourceSpan,
    },
}

/// Standard built-in trusted sanitizer entry points allowed to endorse `Untrusted -> Verified`
/// (while strictly preserving `Secret` confidentiality).
pub const BUILTIN_TRUSTED_SANITIZERS: &[&str] = &[
    "verify_ingress",
    "verify_ingress_map",
    "verify_jwt",
    "verify_signature",
    "verify_hmac",
    "verify_mac",
    "verify_digest",
    "verify_key",
    "verify_schema",
    "verify_bounds",
    "verify_amount",
    "verify_transfer_amount",
    "verify_utf8",
    "verify_url",
    "verify_sql_param",
];

/// Returns `true` iff `callee` is in the built-in trusted sanitizer allowlist.
#[inline]
#[must_use]
pub fn is_builtin_trusted_sanitizer(callee: &str) -> bool {
    BUILTIN_TRUSTED_SANITIZERS.contains(&callee)
}

/// Static Information-Flow Control and Constant-Time Side-Channel Analyzer.
///
/// Backed strictly by `BTreeMap`/`BTreeSet` for deterministic ordering across all platforms.
#[derive(Debug, Clone)]
pub struct IfcCtAnalyzer {
    env: BTreeMap<String, SecurityLabel>,
    trusted_sanitizers: BTreeSet<String>,
    diagnostics: Vec<IfcCtDiagnostic>,
}

impl Default for IfcCtAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn merge_outer_env(
    base: &mut BTreeMap<String, SecurityLabel>,
    branch_env: &BTreeMap<String, SecurityLabel>,
) -> bool {
    let mut changed = false;
    for (name, base_label) in base.iter_mut() {
        if let Some(&branch_label) = branch_env.get(name) {
            let joined = base_label.join(branch_label);
            if joined != *base_label {
                *base_label = joined;
                changed = true;
            }
        }
    }
    changed
}

impl IfcCtAnalyzer {
    /// Creates an empty analyzer preloaded with built-in trusted sanitizers and no diagnostics.
    #[must_use]
    pub fn new() -> Self {
        Self {
            env: BTreeMap::new(),
            trusted_sanitizers: BTreeSet::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Registers an explicitly audited trusted sanitizer function name in the allowlist.
    pub fn register_trusted_sanitizer(&mut self, name: impl Into<String>) {
        self.trusted_sanitizers.insert(name.into());
    }

    /// Returns `true` iff `callee` is explicitly present in this analyzer's trusted sanitizer allowlist.
    #[inline]
    #[must_use]
    pub fn is_trusted_sanitizer(&self, callee: &str) -> bool {
        is_builtin_trusted_sanitizer(callee)
            || (!self.trusted_sanitizers.is_empty() && self.trusted_sanitizers.contains(callee))
    }

    #[inline]
    fn apply_trusted_sanitizer(&self, callee: &str, input: SecurityLabel) -> SecurityLabel {
        if self.is_trusted_sanitizer(callee) {
            SecurityLabel::new(input.confidentiality, Integrity::Verified)
        } else {
            input
        }
    }

    /// Binds a variable name to a [`SecurityLabel`] in the typing environment.
    pub fn bind(&mut self, name: impl Into<String>, label: SecurityLabel) {
        self.env.insert(name.into(), label);
    }

    /// Looks up the current [`SecurityLabel`] of `name`.
    #[inline]
    #[must_use]
    pub fn label_of(&self, name: &str) -> Option<SecurityLabel> {
        self.env.get(name).copied()
    }

    /// Returns all accumulated diagnostics in deterministic emission order.
    #[must_use]
    pub fn diagnostics(&self) -> &[IfcCtDiagnostic] {
        &self.diagnostics
    }

    /// Clears accumulated diagnostics while preserving the variable environment.
    pub fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
    }

    /// Returns `true` if no security violations were detected.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// Returns `true` if at least one diagnostic matches `kind`.
    #[must_use]
    pub fn has_violation(&self, kind: IfcCtViolationKind) -> bool {
        for diag in &self.diagnostics {
            if diag.kind == kind {
                return true;
            }
        }
        false
    }

    /// Returns `true` if at least one diagnostic carries `code`.
    #[must_use]
    pub fn has_code(&self, code: &str) -> bool {
        for diag in &self.diagnostics {
            if diag.code == code {
                return true;
            }
        }
        false
    }

    /// Analyzes a sequence of statements starting from `SecurityLabel::PUBLIC` program counter.
    ///
    /// Returns `Ok(())` when zero violations are recorded, or `Err(diagnostics)` otherwise.
    pub fn analyze_block(&mut self, stmts: &[IfcStmt]) -> Result<(), Vec<IfcCtDiagnostic>> {
        for stmt in stmts {
            self.analyze_stmt(stmt, SecurityLabel::PUBLIC);
        }
        if self.diagnostics.is_empty() {
            Ok(())
        } else {
            Err(self.diagnostics.clone())
        }
    }

    /// Analyzes a single statement under program-counter label `pc`.
    pub fn analyze_stmt(&mut self, stmt: &IfcStmt, pc: SecurityLabel) {
        match stmt {
            IfcStmt::Let {
                name,
                declared,
                value,
                span,
            } => {
                let val_label = self.eval_expr(value, pc);
                let effective = val_label.join(pc);
                let new_label = if let Some(target) = *declared {
                    self.check_label_flow(
                        name,
                        val_label,
                        pc,
                        target,
                        "let_binding",
                        *span,
                    );
                    target.join(effective)
                } else {
                    effective
                };
                if let Some(slot) = self.env.get_mut(name.as_str()) {
                    *slot = new_label;
                } else {
                    self.env.insert(name.clone(), new_label);
                }
            }
            IfcStmt::Assign { name, value, span } => {
                let val_label = self.eval_expr(value, pc);
                let effective = val_label.join(pc);
                let target = self
                    .env
                    .get(name)
                    .copied()
                    .unwrap_or(SecurityLabel::PUBLIC);
                self.check_label_flow(name, val_label, pc, target, "assign", *span);
                if let Some(slot) = self.env.get_mut(name) {
                    *slot = slot.join(effective);
                }
            }
            IfcStmt::When {
                cond,
                then_body,
                else_body,
                span,
            } => {
                let cond_label = self.check_branch(BranchKind::When, cond, pc, *span);
                let branch_pc = pc.join(cond_label);
                if then_body.is_empty() && else_body.is_empty() {
                    return;
                }
                if else_body.is_empty() {
                    let mut merged = self.env.clone();
                    for s in then_body {
                        self.analyze_stmt(s, branch_pc);
                    }
                    merge_outer_env(&mut merged, &self.env);
                    self.env = merged;
                } else if then_body.is_empty() {
                    let mut merged = self.env.clone();
                    for s in else_body {
                        self.analyze_stmt(s, branch_pc);
                    }
                    merge_outer_env(&mut merged, &self.env);
                    self.env = merged;
                } else {
                    let saved_env = self.env.clone();
                    for s in then_body {
                        self.analyze_stmt(s, branch_pc);
                    }
                    let then_env = std::mem::replace(&mut self.env, saved_env.clone());
                    for s in else_body {
                        self.analyze_stmt(s, branch_pc);
                    }
                    // Merge outer-variable taint/secrecy updates from both branches without
                    // leaking branch-local `let` bindings out of scope.
                    let mut merged = saved_env;
                    merge_outer_env(&mut merged, &then_env);
                    merge_outer_env(&mut merged, &self.env);
                    self.env = merged;
                }
            }
            IfcStmt::Match {
                scrutinee,
                arms,
                span,
            } => {
                let scrutinee_label = self.check_branch(BranchKind::Match, scrutinee, pc, *span);
                let branch_pc = pc.join(scrutinee_label);
                if arms.is_empty() {
                    return;
                }
                if arms.len() == 1 {
                    let mut merged = self.env.clone();
                    for s in &arms[0] {
                        self.analyze_stmt(s, branch_pc);
                    }
                    merge_outer_env(&mut merged, &self.env);
                    self.env = merged;
                } else {
                    let mut saved_env = Some(self.env.clone());
                    let mut merged = self.env.clone();
                    let last_idx = arms.len() - 1;
                    for (idx, arm) in arms.iter().enumerate() {
                        if idx > 0 {
                            if idx == last_idx {
                                if let Some(saved) = saved_env.take() {
                                    self.env = saved;
                                }
                            } else if let Some(ref saved) = saved_env {
                                self.env = saved.clone();
                            }
                        }
                        for s in arm {
                            self.analyze_stmt(s, branch_pc);
                        }
                        merge_outer_env(&mut merged, &self.env);
                    }
                    self.env = merged;
                }
            }
            IfcStmt::Loop { cond, body, span } => {
                let mut merged = self.env.clone();
                // Fixed-point iteration (height of 2D lattice is 2 per variable, so
                // iterating until outer environment stabilizes catches loop-carried flows).
                let max_iters = merged.len().saturating_mul(2).saturating_add(2);
                for iter in 0..max_iters {
                    if iter > 0 {
                        self.env = merged.clone();
                    }
                    let cond_label = self.check_branch(BranchKind::Loop, cond, pc, *span);
                    let loop_pc = pc.join(cond_label);
                    for s in body {
                        self.analyze_stmt(s, loop_pc);
                    }
                    if !merge_outer_env(&mut merged, &self.env) {
                        break;
                    }
                }
                self.env = merged;
            }
            IfcStmt::EmitSink { sink, expr, span } => {
                self.check_sink(*sink, expr, pc, *span);
            }
            IfcStmt::Return {
                expr,
                declared_return,
                span,
            } => {
                let val_label = self.eval_expr(expr, pc);
                self.check_label_flow(
                    "return",
                    val_label,
                    pc,
                    *declared_return,
                    "return",
                    *span,
                );
            }
            IfcStmt::ExprStmt { expr, span: _ } => {
                let _ = self.eval_expr(expr, pc);
            }
        }
    }

    /// Evaluates an expression, emitting any inline timing-index or untrusted-arithmetic
    /// violations and returning the resulting [`SecurityLabel`].
    pub fn eval_expr(&mut self, expr: &IfcExpr, pc: SecurityLabel) -> SecurityLabel {
        match expr {
            IfcExpr::Literal(label) => *label,
            IfcExpr::Var(name) => self
                .env
                .get(name)
                .copied()
                .unwrap_or(SecurityLabel::UNTRUSTED),
            IfcExpr::Unary { op: _, operand } => self.eval_expr(operand, pc),
            IfcExpr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let left_label = self.eval_expr(left, pc);
                let right_label = self.eval_expr(right, pc);
                if is_arithmetic_op(op) {
                    if left_label.is_untrusted() {
                        self.emit_untrusted_sink(
                            expr_symbol(left),
                            left_label,
                            SinkKind::Arithmetic,
                            *span,
                        );
                    }
                    if right_label.is_untrusted() {
                        self.emit_untrusted_sink(
                            expr_symbol(right),
                            right_label,
                            SinkKind::Arithmetic,
                            *span,
                        );
                    }
                }
                if is_variable_time_div_mod_op(op) {
                    if left_label.is_secret() {
                        self.emit_timing_op(expr_symbol(left), left_label, op, *span);
                    }
                    if right_label.is_secret() {
                        self.emit_timing_op(expr_symbol(right), right_label, op, *span);
                    }
                }
                left_label.join(right_label)
            }
            IfcExpr::ArrayIndex { array, index, span } => {
                let array_label = self.eval_expr(array, pc);
                let index_label = self.eval_expr(index, pc);
                if index_label.is_secret() {
                    self.emit_timing_branch(
                        expr_symbol(index),
                        index_label,
                        BranchKind::ArrayIndex,
                        *span,
                    );
                }
                array_label.join(index_label)
            }
            IfcExpr::SanitizeCall {
                verifier,
                arg,
                span: _,
            } => {
                let arg_label = self.eval_expr(arg, pc);
                self.apply_trusted_sanitizer(verifier, arg_label)
            }
            IfcExpr::CtSelect {
                cond,
                on_true,
                on_false,
            } => {
                let cond_label = self.eval_expr(cond, pc);
                let true_label = self.eval_expr(on_true, pc);
                let false_label = self.eval_expr(on_false, pc);
                cond_label.join(true_label).join(false_label)
            }
            IfcExpr::CtCompare { left, right } => {
                let left_label = self.eval_expr(left, pc);
                let right_label = self.eval_expr(right, pc);
                left_label.join(right_label)
            }
            IfcExpr::Call {
                callee,
                args,
                span: _,
            } => {
                let mut joined = SecurityLabel::PUBLIC;
                for arg in args {
                    let arg_label = self.eval_expr(arg, pc);
                    joined = joined.join(arg_label);
                }
                self.apply_trusted_sanitizer(callee, joined)
            }
        }
    }

    /// Checks a branch or indexing condition for secret-dependent timing side channels.
    pub fn check_branch(
        &mut self,
        kind: BranchKind,
        cond: &IfcExpr,
        pc: SecurityLabel,
        span: SourceSpan,
    ) -> SecurityLabel {
        let cond_label = self.eval_expr(cond, pc);
        if cond_label.is_secret() {
            self.emit_timing_branch(expr_symbol(cond), cond_label, kind, span);
        }
        cond_label
    }

    /// Checks an expression flowing into `sink` under program-counter label `pc`.
    pub fn check_sink(
        &mut self,
        sink: SinkKind,
        expr: &IfcExpr,
        pc: SecurityLabel,
        span: SourceSpan,
    ) {
        let expr_label = self.eval_expr(expr, pc);
        let effective = expr_label.join(pc);
        let leak_secret = sink.forbids_secret() && effective.is_secret();
        let untrusted_sink = sink.forbids_untrusted() && effective.is_untrusted();

        if leak_secret && untrusted_sink {
            let sym = expr_symbol(expr);
            self.emit_secret_leak(sym.clone(), effective, sink.as_str(), span);
            self.emit_untrusted_sink(sym, effective, sink, span);
        } else if leak_secret {
            let sym = expr_symbol(expr);
            self.emit_secret_leak(sym, effective, sink.as_str(), span);
        } else if untrusted_sink {
            let sym = expr_symbol(expr);
            self.emit_untrusted_sink(sym, effective, sink, span);
        }
    }

    fn push_diag(&mut self, diag: IfcCtDiagnostic) {
        if !self.diagnostics.contains(&diag) {
            self.diagnostics.push(diag);
        }
    }

    fn check_label_flow(
        &mut self,
        symbol: &str,
        val_label: SecurityLabel,
        pc: SecurityLabel,
        target: SecurityLabel,
        context: &str,
        span: SourceSpan,
    ) {
        let effective = val_label.join(pc);
        if effective.is_secret() && !target.is_secret() {
            self.emit_secret_leak(symbol.to_owned(), effective, context, span);
        }
        if effective.is_untrusted() && !target.is_untrusted() {
            self.push_diag(IfcCtDiagnostic {
                code: CODE_UNTRUSTED_SINK,
                kind: IfcCtViolationKind::UntrustedSink,
                span,
                symbol: symbol.to_owned(),
                label: effective,
                context: context.to_owned(),
                message: format!(
                    "unsanitized Untrusted value cannot flow into {target} target '{symbol}' without verify_* sanitization"
                ),
            });
        }
    }

    fn emit_secret_leak(
        &mut self,
        symbol: String,
        label: SecurityLabel,
        context: &str,
        span: SourceSpan,
    ) {
        let message = format!(
            "Secret<T> value '{symbol}' is forbidden from flowing into observable sink '{context}'"
        );
        self.push_diag(IfcCtDiagnostic {
            code: CODE_SECRET_LEAK,
            kind: IfcCtViolationKind::SecretLeak,
            span,
            symbol,
            label,
            context: context.to_owned(),
            message,
        });
    }

    fn emit_timing_branch(
        &mut self,
        symbol: String,
        label: SecurityLabel,
        kind: BranchKind,
        span: SourceSpan,
    ) {
        let kind_str = kind.as_str();
        let message = format!(
            "Secret<T> value '{symbol}' is forbidden as a {kind_str} condition/index (timing side-channel)"
        );
        self.push_diag(IfcCtDiagnostic {
            code: CODE_TIMING_BRANCH,
            kind: IfcCtViolationKind::TimingBranch,
            span,
            symbol,
            label,
            context: kind_str.to_owned(),
            message,
        });
    }

    fn emit_timing_op(
        &mut self,
        symbol: String,
        label: SecurityLabel,
        op: &str,
        span: SourceSpan,
    ) {
        let message = format!(
            "Secret<T> value '{symbol}' is forbidden in non-constant-time operator '{op}' (timing side-channel)"
        );
        self.push_diag(IfcCtDiagnostic {
            code: CODE_TIMING_BRANCH,
            kind: IfcCtViolationKind::TimingBranch,
            span,
            symbol,
            label,
            context: format!("var_time_op({op})"),
            message,
        });
    }

    fn emit_untrusted_sink(
        &mut self,
        symbol: String,
        label: SecurityLabel,
        sink: SinkKind,
        span: SourceSpan,
    ) {
        let sink_str = sink.as_str();
        let message = format!(
            "Untrusted<T> value '{symbol}' must pass through an allowlisted verifier before entering '{sink_str}' sink"
        );
        self.push_diag(IfcCtDiagnostic {
            code: CODE_UNTRUSTED_SINK,
            kind: IfcCtViolationKind::UntrustedSink,
            span,
            symbol,
            label,
            context: sink_str.to_owned(),
            message,
        });
    }
}

/// Applies explicit trusted-sanitizer allowlist rules over the 2D product lattice:
/// - Only explicitly allowlisted built-in sanitizers (`BUILTIN_TRUSTED_SANITIZERS`) endorse
///   integrity `Untrusted -> Verified` while STRICTLY preserving confidentiality.
/// - Any non-allowlisted function (even if prefixed with `verify_`) preserves the input label unchanged.
#[inline]
#[must_use]
pub fn apply_sanitizer(callee: &str, input: SecurityLabel) -> SecurityLabel {
    if is_builtin_trusted_sanitizer(callee) {
        SecurityLabel::new(input.confidentiality, Integrity::Verified)
    } else {
        input
    }
}

#[inline]
fn is_arithmetic_op(op: &str) -> bool {
    matches!(
        op,
        "+" | "-"
            | "*"
            | "/"
            | "%"
            | "checked_add"
            | "checked_sub"
            | "checked_mul"
            | "checked_div"
            | "checked_rem"
    )
}

#[inline]
fn is_variable_time_div_mod_op(op: &str) -> bool {
    matches!(op, "/" | "%" | "checked_div" | "checked_rem" | "div_euclid" | "rem_euclid")
}

fn expr_symbol(expr: &IfcExpr) -> String {
    match expr {
        IfcExpr::Literal(label) => format!("<literal:{label}>"),
        IfcExpr::Var(name) => name.clone(),
        IfcExpr::Unary { op, operand } => format!("{op}({})", expr_symbol(operand)),
        IfcExpr::Binary { op, left, right, .. } => {
            format!("({} {op} {})", expr_symbol(left), expr_symbol(right))
        }
        IfcExpr::ArrayIndex { array, index, .. } => {
            format!("{}[{}]", expr_symbol(array), expr_symbol(index))
        }
        IfcExpr::SanitizeCall { verifier, arg, .. } => {
            format!("{verifier}({})", expr_symbol(arg))
        }
        IfcExpr::CtSelect {
            cond,
            on_true,
            on_false,
        } => format!(
            "ct_select({}, {}, {})",
            expr_symbol(cond),
            expr_symbol(on_true),
            expr_symbol(on_false)
        ),
        IfcExpr::CtCompare { left, right } => {
            format!("ct_eq({}, {})", expr_symbol(left), expr_symbol(right))
        }
        IfcExpr::Call { callee, .. } => format!("{callee}(...)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_LABELS: [SecurityLabel; 4] = [
        SecurityLabel::PUBLIC,
        SecurityLabel::UNTRUSTED,
        SecurityLabel::SECRET,
        SecurityLabel::SECRET_UNTRUSTED,
    ];

    #[test]
    fn test_product_lattice_partial_order_and_taint_preservation() {
        // Reflexivity, antisymmetry, transitivity, commutativity, associativity over all 4 points.
        for &a in &ALL_LABELS {
            assert!(a.flows_to(a));
            assert_eq!(a.join(a), a);
            assert_eq!(a.meet(a), a);
            for &b in &ALL_LABELS {
                if a.flows_to(b) && b.flows_to(a) {
                    assert_eq!(a, b);
                }
                assert_eq!(a.join(b), b.join(a));
                assert_eq!(a.meet(b), b.meet(a));
                assert!(a.flows_to(a.join(b)));
                assert!(b.flows_to(a.join(b)));
                assert!(a.meet(b).flows_to(a));
                assert!(a.meet(b).flows_to(b));
                for &c in &ALL_LABELS {
                    if a.flows_to(b) && b.flows_to(c) {
                        assert!(a.flows_to(c));
                    }
                    assert_eq!(a.join(b).join(c), a.join(b.join(c)));
                    assert_eq!(a.meet(b).meet(c), a.meet(b.meet(c)));
                }
            }
        }

        // Monotonicity of join and meet.
        for &a in &ALL_LABELS {
            for &a2 in &ALL_LABELS {
                if !a.flows_to(a2) {
                    continue;
                }
                for &b in &ALL_LABELS {
                    for &b2 in &ALL_LABELS {
                        if !b.flows_to(b2) {
                            continue;
                        }
                        assert!(a.join(b).flows_to(a2.join(b2)));
                        assert!(a.meet(b).flows_to(a2.meet(b2)));
                    }
                }
            }
        }

        // Incomparability of SECRET and UNTRUSTED; join MUST retain both secrecy and taint!
        assert!(!SecurityLabel::SECRET.flows_to(SecurityLabel::UNTRUSTED));
        assert!(!SecurityLabel::UNTRUSTED.flows_to(SecurityLabel::SECRET));
        assert_eq!(
            SecurityLabel::SECRET.partial_cmp(&SecurityLabel::UNTRUSTED),
            None
        );

        let joined = SecurityLabel::SECRET.join(SecurityLabel::UNTRUSTED);
        assert_eq!(joined, SecurityLabel::SECRET_UNTRUSTED);
        assert!(joined.is_secret());
        assert!(joined.is_untrusted());
        assert!(!joined.is_clean());
    }

    #[test]
    fn test_secret_join_untrusted_cannot_bypass_untrusted_sink_guard() {
        let mut analyzer = IfcCtAnalyzer::new();
        analyzer.bind("secret_key", SecurityLabel::SECRET);
        analyzer.bind("user_input", SecurityLabel::UNTRUSTED);

        let stmts = vec![
            IfcStmt::Let {
                name: "mixed".to_owned(),
                declared: None,
                value: IfcExpr::CtCompare {
                    left: Box::new(IfcExpr::Var("secret_key".to_owned())),
                    right: Box::new(IfcExpr::Var("user_input".to_owned())),
                },
                span: SourceSpan::new(1, 1),
            },
            // Flowing `mixed` into Storage MUST still be rejected as UntrustedSink!
            IfcStmt::EmitSink {
                sink: SinkKind::Storage,
                expr: IfcExpr::Var("mixed".to_owned()),
                span: SourceSpan::new(2, 1),
            },
        ];

        let res = analyzer.analyze_block(&stmts);
        assert!(res.is_err());
        assert_eq!(
            analyzer.label_of("mixed"),
            Some(SecurityLabel::SECRET_UNTRUSTED)
        );
        assert!(analyzer.has_violation(IfcCtViolationKind::UntrustedSink));
        assert!(analyzer.has_code(CODE_UNTRUSTED_SINK));
    }

    #[test]
    fn test_when_match_loop_preserve_outer_variable_taint_propagation() {
        // 1. When branch taints outer variable `acc`, followed by Storage sink after `when`.
        let mut a_when = IfcCtAnalyzer::new();
        a_when.bind("flag", SecurityLabel::PUBLIC);
        a_when.bind("tainted", SecurityLabel::UNTRUSTED);
        a_when.bind("acc", SecurityLabel::UNTRUSTED);
        a_when.bind("outer", SecurityLabel::PUBLIC);

        let stmts_when = vec![
            IfcStmt::When {
                cond: IfcExpr::Var("flag".to_owned()),
                then_body: vec![IfcStmt::Assign {
                    name: "outer".to_owned(),
                    value: IfcExpr::Var("tainted".to_owned()),
                    span: SourceSpan::new(10, 4),
                }],
                else_body: vec![],
                span: SourceSpan::new(9, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Storage,
                expr: IfcExpr::Var("outer".to_owned()),
                span: SourceSpan::new(12, 1),
            },
        ];
        assert!(a_when.analyze_block(&stmts_when).is_err());
        assert_eq!(a_when.label_of("outer"), Some(SecurityLabel::UNTRUSTED));
        assert!(a_when.has_code(CODE_UNTRUSTED_SINK));

        // 2. Match arm taints outer variable `res` under untrusted scrutinee.
        let mut a_match = IfcCtAnalyzer::new();
        a_match.bind("raw_tag", SecurityLabel::UNTRUSTED);
        a_match.bind("res", SecurityLabel::PUBLIC);

        let stmts_match = vec![
            IfcStmt::Match {
                scrutinee: IfcExpr::Var("raw_tag".to_owned()),
                arms: vec![vec![IfcStmt::Assign {
                    name: "res".to_owned(),
                    value: IfcExpr::Literal(SecurityLabel::PUBLIC),
                    span: SourceSpan::new(20, 4),
                }]],
                span: SourceSpan::new(19, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Network,
                expr: IfcExpr::Var("res".to_owned()),
                span: SourceSpan::new(22, 1),
            },
        ];
        assert!(a_match.analyze_block(&stmts_match).is_err());
        assert_eq!(a_match.label_of("res"), Some(SecurityLabel::UNTRUSTED));

        // 3. Loop body taints outer variable `sum` and persists after loop exits.
        let mut a_loop = IfcCtAnalyzer::new();
        a_loop.bind("cond", SecurityLabel::PUBLIC);
        a_loop.bind("raw_val", SecurityLabel::UNTRUSTED);
        a_loop.bind("sum", SecurityLabel::PUBLIC);

        let stmts_loop = vec![
            IfcStmt::Loop {
                cond: IfcExpr::Var("cond".to_owned()),
                body: vec![IfcStmt::Assign {
                    name: "sum".to_owned(),
                    value: IfcExpr::Var("raw_val".to_owned()),
                    span: SourceSpan::new(30, 4),
                }],
                span: SourceSpan::new(29, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::ZoneAInvariant,
                expr: IfcExpr::Var("sum".to_owned()),
                span: SourceSpan::new(32, 1),
            },
        ];
        assert!(a_loop.analyze_block(&stmts_loop).is_err());
        assert_eq!(a_loop.label_of("sum"), Some(SecurityLabel::UNTRUSTED));
    }

    #[test]
    fn test_rejects_secret_leak_to_log_trace_error_and_public_output() {
        let forbidden_sinks = [
            SinkKind::Log,
            SinkKind::Trace,
            SinkKind::ErrorText,
            SinkKind::PublicOutput,
        ];

        for (idx, sink) in forbidden_sinks.iter().enumerate() {
            let mut analyzer = IfcCtAnalyzer::new();
            analyzer.bind("api_key", SecurityLabel::SECRET);

            let stmts = vec![IfcStmt::EmitSink {
                sink: *sink,
                expr: IfcExpr::Var("api_key".to_owned()),
                span: SourceSpan::new((idx as u32) + 10, 4),
            }];

            let res = analyzer.analyze_block(&stmts);
            assert!(res.is_err(), "sink {:?} must reject Secret<T>", sink);
            assert!(analyzer.has_violation(IfcCtViolationKind::SecretLeak));
            assert!(analyzer.has_code(CODE_SECRET_LEAK));
            assert_eq!(analyzer.diagnostics().len(), 1);
            assert_eq!(analyzer.diagnostics()[0].code, "E-SEC-SECRET-LEAK");
        }
    }

    #[test]
    fn test_rejects_secret_return_as_public_and_verify_cannot_declassify_secret() {
        let mut analyzer = IfcCtAnalyzer::new();
        analyzer.bind("master_key", SecurityLabel::SECRET_UNTRUSTED);

        let stmts = vec![
            IfcStmt::Let {
                name: "laundered".to_owned(),
                declared: None,
                value: IfcExpr::SanitizeCall {
                    verifier: "verify_key".to_owned(),
                    arg: Box::new(IfcExpr::Var("master_key".to_owned())),
                    span: SourceSpan::new(2, 1),
                },
                span: SourceSpan::new(2, 1),
            },
            IfcStmt::Return {
                expr: IfcExpr::Var("laundered".to_owned()),
                declared_return: SecurityLabel::PUBLIC,
                span: SourceSpan::new(3, 1),
            },
        ];

        let res = analyzer.analyze_block(&stmts);
        assert!(res.is_err());
        assert_eq!(analyzer.label_of("laundered"), Some(SecurityLabel::SECRET));
        assert!(analyzer.has_code(CODE_SECRET_LEAK));
    }

    #[test]
    fn test_rejects_secret_timing_branches_and_array_index() {
        let mut a_when = IfcCtAnalyzer::new();
        a_when.bind("secret_bit", SecurityLabel::SECRET);
        let res_when = a_when.analyze_block(&[IfcStmt::When {
            cond: IfcExpr::Var("secret_bit".to_owned()),
            then_body: vec![],
            else_body: vec![],
            span: SourceSpan::new(10, 2),
        }]);
        assert!(res_when.is_err());
        assert!(a_when.has_violation(IfcCtViolationKind::TimingBranch));
        assert!(a_when.has_code(CODE_TIMING_BRANCH));

        let mut a_match = IfcCtAnalyzer::new();
        a_match.bind("secret_tag", SecurityLabel::SECRET);
        let res_match = a_match.analyze_block(&[IfcStmt::Match {
            scrutinee: IfcExpr::Var("secret_tag".to_owned()),
            arms: vec![vec![], vec![]],
            span: SourceSpan::new(20, 2),
        }]);
        assert!(res_match.is_err());
        assert!(a_match.has_code(CODE_TIMING_BRANCH));

        let mut a_loop = IfcCtAnalyzer::new();
        a_loop.bind("secret_rounds", SecurityLabel::SECRET);
        let res_loop = a_loop.analyze_block(&[IfcStmt::Loop {
            cond: IfcExpr::Var("secret_rounds".to_owned()),
            body: vec![],
            span: SourceSpan::new(30, 2),
        }]);
        assert!(res_loop.is_err());
        assert!(a_loop.has_code(CODE_TIMING_BRANCH));

        let mut a_idx = IfcCtAnalyzer::new();
        a_idx.bind("sbox", SecurityLabel::PUBLIC);
        a_idx.bind("secret_byte", SecurityLabel::SECRET);
        let res_idx = a_idx.analyze_block(&[IfcStmt::Let {
            name: "out".to_owned(),
            declared: Some(SecurityLabel::SECRET),
            value: IfcExpr::ArrayIndex {
                array: Box::new(IfcExpr::Var("sbox".to_owned())),
                index: Box::new(IfcExpr::Var("secret_byte".to_owned())),
                span: SourceSpan::new(40, 12),
            },
            span: SourceSpan::new(40, 2),
        }]);
        assert!(res_idx.is_err());
        assert!(a_idx.has_code(CODE_TIMING_BRANCH));
    }

    #[test]
    fn test_allows_constant_time_select_and_compare_on_secret() {
        let mut analyzer = IfcCtAnalyzer::new();
        analyzer.bind("expected_mac", SecurityLabel::SECRET);
        analyzer.bind("actual_mac", SecurityLabel::SECRET);
        analyzer.bind("fallback_key", SecurityLabel::SECRET);

        let stmts = vec![
            IfcStmt::Let {
                name: "eq_flag".to_owned(),
                declared: Some(SecurityLabel::SECRET),
                value: IfcExpr::CtCompare {
                    left: Box::new(IfcExpr::Var("expected_mac".to_owned())),
                    right: Box::new(IfcExpr::Var("actual_mac".to_owned())),
                },
                span: SourceSpan::new(5, 1),
            },
            IfcStmt::Let {
                name: "selected".to_owned(),
                declared: Some(SecurityLabel::SECRET),
                value: IfcExpr::CtSelect {
                    cond: Box::new(IfcExpr::Var("eq_flag".to_owned())),
                    on_true: Box::new(IfcExpr::Var("expected_mac".to_owned())),
                    on_false: Box::new(IfcExpr::Var("fallback_key".to_owned())),
                },
                span: SourceSpan::new(6, 1),
            },
        ];

        assert!(analyzer.analyze_block(&stmts).is_ok());
        assert!(analyzer.is_clean());
        assert_eq!(analyzer.label_of("selected"), Some(SecurityLabel::SECRET));
    }

    #[test]
    fn test_allows_verify_sanitized_untrusted_into_all_sinks() {
        let mut ok_analyzer = IfcCtAnalyzer::new();
        ok_analyzer.bind("raw_transfer", SecurityLabel::UNTRUSTED);
        ok_analyzer.bind("ledger_balance", SecurityLabel::VERIFIED);

        let stmts = vec![
            IfcStmt::Let {
                name: "verified_amount".to_owned(),
                declared: Some(SecurityLabel::VERIFIED),
                value: IfcExpr::SanitizeCall {
                    verifier: "verify_transfer_amount".to_owned(),
                    arg: Box::new(IfcExpr::Var("raw_transfer".to_owned())),
                    span: SourceSpan::new(80, 1),
                },
                span: SourceSpan::new(80, 1),
            },
            IfcStmt::Let {
                name: "new_balance".to_owned(),
                declared: Some(SecurityLabel::VERIFIED),
                value: IfcExpr::Binary {
                    op: "checked_add".to_owned(),
                    left: Box::new(IfcExpr::Var("ledger_balance".to_owned())),
                    right: Box::new(IfcExpr::Var("verified_amount".to_owned())),
                    span: SourceSpan::new(81, 12),
                },
                span: SourceSpan::new(81, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::ZoneAInvariant,
                expr: IfcExpr::Var("new_balance".to_owned()),
                span: SourceSpan::new(82, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Storage,
                expr: IfcExpr::Var("new_balance".to_owned()),
                span: SourceSpan::new(83, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Network,
                expr: IfcExpr::Var("new_balance".to_owned()),
                span: SourceSpan::new(84, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Log,
                expr: IfcExpr::Var("new_balance".to_owned()),
                span: SourceSpan::new(85, 1),
            },
        ];

        assert!(ok_analyzer.analyze_block(&stmts).is_ok());
        assert!(ok_analyzer.is_clean());
        assert_eq!(
            ok_analyzer.label_of("verified_amount"),
            Some(SecurityLabel::VERIFIED)
        );
        assert_eq!(
            ok_analyzer.label_of("new_balance"),
            Some(SecurityLabel::VERIFIED)
        );
    }

    #[test]
    fn test_hardened_ifc_network_storage_allowlist_unbound_and_secret_div_mod() {
        // 1. Secret must be rejected at Network and Storage sinks
        for sink in [SinkKind::Network, SinkKind::Storage] {
            let mut a = IfcCtAnalyzer::new();
            a.bind("priv_key", SecurityLabel::SECRET);
            let res = a.analyze_block(&[IfcStmt::EmitSink {
                sink,
                expr: IfcExpr::Var("priv_key".to_owned()),
                span: SourceSpan::new(1, 1),
            }]);
            assert!(res.is_err());
            assert!(a.has_violation(IfcCtViolationKind::SecretLeak));
        }

        // 2. Arbitrary verify_* prefix no longer bypasses untrusted taint
        let mut a_bypass = IfcCtAnalyzer::new();
        a_bypass.bind("raw", SecurityLabel::UNTRUSTED);
        let res = a_bypass.analyze_block(&[
            IfcStmt::Let {
                name: "fake".to_owned(),
                declared: None,
                value: IfcExpr::Call {
                    callee: "verify_evil_noop".to_owned(),
                    args: vec![IfcExpr::Var("raw".to_owned())],
                    span: SourceSpan::new(2, 1),
                },
                span: SourceSpan::new(2, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Storage,
                expr: IfcExpr::Var("fake".to_owned()),
                span: SourceSpan::new(3, 1),
            },
        ]);
        assert!(res.is_err());
        assert_eq!(a_bypass.label_of("fake"), Some(SecurityLabel::UNTRUSTED));
        assert!(a_bypass.has_violation(IfcCtViolationKind::UntrustedSink));

        // 3. Unbound variable fails closed to UNTRUSTED
        let mut a_unbound = IfcCtAnalyzer::new();
        let res = a_unbound.analyze_block(&[IfcStmt::EmitSink {
            sink: SinkKind::Network,
            expr: IfcExpr::Var("never_bound".to_owned()),
            span: SourceSpan::new(4, 1),
        }]);
        assert!(res.is_err());
        assert!(a_unbound.has_violation(IfcCtViolationKind::UntrustedSink));

        // 4. Secret in `/` and `%` triggers E-SEC-TIMING-BRANCH
        for op in ["/", "%"] {
            let mut a_ct = IfcCtAnalyzer::new();
            a_ct.bind("secret_val", SecurityLabel::SECRET);
            a_ct.bind("divisor", SecurityLabel::PUBLIC);
            let res = a_ct.analyze_block(&[IfcStmt::ExprStmt {
                expr: IfcExpr::Binary {
                    op: op.to_owned(),
                    left: Box::new(IfcExpr::Var("secret_val".to_owned())),
                    right: Box::new(IfcExpr::Var("divisor".to_owned())),
                    span: SourceSpan::new(5, 1),
                },
                span: SourceSpan::new(5, 1),
            }]);
            assert!(res.is_err());
            assert!(a_ct.has_violation(IfcCtViolationKind::TimingBranch));
            assert!(a_ct.has_code(CODE_TIMING_BRANCH));
        }
    }
}
