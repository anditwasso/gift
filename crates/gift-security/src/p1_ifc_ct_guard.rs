// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Information-Flow Control (IFC) Taint Lattice and
//! Constant-Time Side-Channel Static Guard (`IfcCtAnalyzer`).
//!
//! Enforces three non-negotiable static security invariants:
//! 1. `E-SEC-SECRET-LEAK`: `Secret<T>` MUST NOT flow into logs, traces,
//!    error messages, or public outputs (explicitly or via implicit control flow).
//! 2. `E-SEC-TIMING-BRANCH`: `Secret<T>` MUST NOT be used as a `when`, `match`,
//!    or loop condition, nor as an array index (constant-time side-channel defense).
//! 3. `E-SEC-UNTRUSTED-SINK`: `Untrusted<T>` MUST NOT flow into Zone A invariants,
//!    arithmetic operations, or storage/network sinks without explicit `verify_*`
//!    sanitization.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

/// Diagnostic code for `Secret<T>` flowing into logs, traces, error text, or public output.
pub const CODE_SECRET_LEAK: &str = "E-SEC-SECRET-LEAK";

/// Diagnostic code for `Secret<T>` used in `when`/`match`/loop condition or array index.
pub const CODE_TIMING_BRANCH: &str = "E-SEC-TIMING-BRANCH";

/// Diagnostic code for unsanitized `Untrusted<T>` flowing into Zone A, arithmetic, storage, or network sinks.
pub const CODE_UNTRUSTED_SINK: &str = "E-SEC-UNTRUSTED-SINK";

/// Four-point security and taint lattice for static IFC analysis.
///
/// Monotone information-flow partial order (`flows_to`):
/// `Public <= Verified <= Untrusted <= Secret`
///
/// - `Public`: clean, non-secret baseline constants and public values.
/// - `Verified`: clean, non-secret values endorsed by an explicit `verify_*` gate.
/// - `Untrusted`: tainted external or AI-generated values requiring `verify_*` before
///   entering Zone A invariants, arithmetic, storage, or network sinks.
/// - `Secret`: high-confidentiality values prohibited from observable sinks and
///   secret-dependent branches, loops, or array indexing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityLabel {
    Public,
    Untrusted,
    Verified,
    Secret,
}

impl SecurityLabel {
    /// Returns the canonical lattice rank corresponding to the monotone flow order:
    /// `Public (0) <= Verified (1) <= Untrusted (2) <= Secret (3)`.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Public => 0,
            Self::Verified => 1,
            Self::Untrusted => 2,
            Self::Secret => 3,
        }
    }

    /// Monotone information-flow partial order (`self <= target`).
    ///
    /// - `Secret` never flows to any lower label (`Public`, `Verified`, `Untrusted`).
    /// - `Untrusted` never flows to `Verified` or `Public` without explicit `verify_*`.
    /// - `Public` and `Verified` may flow upward into `Untrusted` or `Secret`.
    #[must_use]
    pub const fn flows_to(self, target: Self) -> bool {
        self.rank() <= target.rank()
    }

    /// Least upper bound (join, `a ⊔ b`) in the security lattice.
    ///
    /// Preserves both secrecy (`Secret` dominates all labels) and taint
    /// (`Untrusted` dominates `Public` and `Verified`).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        if self.rank() >= other.rank() {
            self
        } else {
            other
        }
    }

    /// Greatest lower bound (meet, `a ⊓ b`) in the security lattice.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        if self.rank() <= other.rank() {
            self
        } else {
            other
        }
    }

    /// Returns `true` if the label is `Secret`.
    #[must_use]
    pub const fn is_secret(self) -> bool {
        matches!(self, Self::Secret)
    }

    /// Returns `true` if the label is `Untrusted`.
    #[must_use]
    pub const fn is_untrusted(self) -> bool {
        matches!(self, Self::Untrusted)
    }

    /// Returns `true` if the label is clean and non-secret (`Public` or `Verified`).
    #[must_use]
    pub const fn is_clean(self) -> bool {
        matches!(self, Self::Public | Self::Verified)
    }

    /// Canonical label name for diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "Public",
            Self::Untrusted => "Untrusted",
            Self::Verified => "Verified",
            Self::Secret => "Secret",
        }
    }
}

impl Ord for SecurityLabel {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for SecurityLabel {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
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
    #[must_use]
    pub const fn forbids_secret(self) -> bool {
        matches!(
            self,
            Self::Log | Self::Trace | Self::ErrorText | Self::PublicOutput
        )
    }

    /// Returns `true` if unsanitized `Untrusted<T>` is strictly forbidden from flowing into this sink.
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
    /// Binary operation propagating the lattice join of operands.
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
    /// General function call; calls starting with `verify_` endorse `Untrusted` arguments to `Verified`
    /// unless any argument is `Secret`.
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

/// Static Information-Flow Control and Constant-Time Side-Channel Analyzer.
///
/// Backed strictly by `BTreeMap` for deterministic ordering across all platforms.
#[derive(Debug, Clone, Default)]
pub struct IfcCtAnalyzer {
    env: BTreeMap<String, SecurityLabel>,
    diagnostics: Vec<IfcCtDiagnostic>,
}

impl IfcCtAnalyzer {
    /// Creates an empty analyzer with no bindings and no diagnostics.
    #[must_use]
    pub fn new() -> Self {
        Self {
            env: BTreeMap::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Binds a variable name to a [`SecurityLabel`] in the typing environment.
    pub fn bind(&mut self, name: impl Into<String>, label: SecurityLabel) {
        self.env.insert(name.into(), label);
    }

    /// Looks up the current [`SecurityLabel`] of `name`.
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

    /// Analyzes a sequence of statements starting from `SecurityLabel::Public` program counter.
    ///
    /// Returns `Ok(())` when zero violations are recorded, or `Err(diagnostics)` otherwise.
    pub fn analyze_block(&mut self, stmts: &[IfcStmt]) -> Result<(), Vec<IfcCtDiagnostic>> {
        for stmt in stmts {
            self.analyze_stmt(stmt, SecurityLabel::Public);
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
                if let Some(target) = *declared {
                    self.check_label_flow(
                        name,
                        val_label,
                        pc,
                        target,
                        "let_binding",
                        *span,
                    );
                    self.env.insert(name.clone(), target.join(effective));
                } else {
                    self.env.insert(name.clone(), effective);
                }
            }
            IfcStmt::Assign { name, value, span } => {
                let val_label = self.eval_expr(value, pc);
                let target = self
                    .env
                    .get(name)
                    .copied()
                    .unwrap_or(SecurityLabel::Public);
                self.check_label_flow(name, val_label, pc, target, "assign", *span);
            }
            IfcStmt::When {
                cond,
                then_body,
                else_body,
                span,
            } => {
                let cond_label = self.check_branch(BranchKind::When, cond, pc, *span);
                let branch_pc = pc.join(cond_label);
                let saved_env = self.env.clone();
                for s in then_body {
                    self.analyze_stmt(s, branch_pc);
                }
                self.env = saved_env.clone();
                for s in else_body {
                    self.analyze_stmt(s, branch_pc);
                }
                self.env = saved_env;
            }
            IfcStmt::Match {
                scrutinee,
                arms,
                span,
            } => {
                let scrutinee_label = self.check_branch(BranchKind::Match, scrutinee, pc, *span);
                let branch_pc = pc.join(scrutinee_label);
                let saved_env = self.env.clone();
                for arm in arms {
                    self.env = saved_env.clone();
                    for s in arm {
                        self.analyze_stmt(s, branch_pc);
                    }
                }
                self.env = saved_env;
            }
            IfcStmt::Loop { cond, body, span } => {
                let cond_label = self.check_branch(BranchKind::Loop, cond, pc, *span);
                let loop_pc = pc.join(cond_label);
                let saved_env = self.env.clone();
                for s in body {
                    self.analyze_stmt(s, loop_pc);
                }
                self.env = saved_env;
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
                .unwrap_or(SecurityLabel::Public),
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
                apply_sanitizer(verifier, arg_label)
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
                let mut joined = SecurityLabel::Public;
                for arg in args {
                    let arg_label = self.eval_expr(arg, pc);
                    joined = joined.join(arg_label);
                }
                apply_sanitizer(callee, joined)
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
        let sym = expr_symbol(expr);

        if sink.forbids_secret() && effective.is_secret() {
            self.emit_secret_leak(sym.clone(), effective, sink.as_str(), span);
        }

        if sink.forbids_untrusted() && (expr_label.is_untrusted() || pc.is_untrusted()) {
            let taint_label = if expr_label.is_untrusted() {
                expr_label
            } else {
                pc
            };
            self.emit_untrusted_sink(sym, taint_label, sink, span);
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
        } else if (val_label.is_untrusted() || pc.is_untrusted()) && target.is_clean() {
            let taint_label = if val_label.is_untrusted() {
                val_label
            } else {
                pc
            };
            self.diagnostics.push(IfcCtDiagnostic {
                code: CODE_UNTRUSTED_SINK,
                kind: IfcCtViolationKind::UntrustedSink,
                span,
                symbol: symbol.to_owned(),
                label: taint_label,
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
        self.diagnostics.push(IfcCtDiagnostic {
            code: CODE_SECRET_LEAK,
            kind: IfcCtViolationKind::SecretLeak,
            span,
            symbol: symbol.clone(),
            label,
            context: context.to_owned(),
            message: format!(
                "Secret<T> value '{symbol}' is forbidden from flowing into observable sink '{context}'"
            ),
        });
    }

    fn emit_timing_branch(
        &mut self,
        symbol: String,
        label: SecurityLabel,
        kind: BranchKind,
        span: SourceSpan,
    ) {
        self.diagnostics.push(IfcCtDiagnostic {
            code: CODE_TIMING_BRANCH,
            kind: IfcCtViolationKind::TimingBranch,
            span,
            symbol: symbol.clone(),
            label,
            context: kind.as_str().to_owned(),
            message: format!(
                "Secret<T> value '{symbol}' is forbidden as a {} condition/index (timing side-channel)",
                kind.as_str()
            ),
        });
    }

    fn emit_untrusted_sink(
        &mut self,
        symbol: String,
        label: SecurityLabel,
        sink: SinkKind,
        span: SourceSpan,
    ) {
        self.diagnostics.push(IfcCtDiagnostic {
            code: CODE_UNTRUSTED_SINK,
            kind: IfcCtViolationKind::UntrustedSink,
            span,
            symbol: symbol.clone(),
            label,
            context: sink.as_str().to_owned(),
            message: format!(
                "Untrusted<T> value '{symbol}' must pass through verify_* before entering '{}' sink",
                sink.as_str()
            ),
        });
    }
}

/// Applies `verify_*` sanitization rules:
/// - `verify_*` endorses `Untrusted` (and `Public`) to `Verified`.
/// - `verify_*` NEVER declassifies `Secret` (secrecy is strictly preserved).
/// - Any non-`verify_*` function preserves the input label unchanged.
#[must_use]
pub fn apply_sanitizer(callee: &str, input: SecurityLabel) -> SecurityLabel {
    if callee.starts_with("verify_") && callee.len() > "verify_".len() {
        match input {
            SecurityLabel::Secret => SecurityLabel::Secret,
            SecurityLabel::Public | SecurityLabel::Untrusted | SecurityLabel::Verified => {
                SecurityLabel::Verified
            }
        }
    } else {
        input
    }
}

fn is_arithmetic_op(op: &str) -> bool {
    matches!(
        op,
        "+" | "-" | "*" | "/" | "%" | "checked_add" | "checked_sub" | "checked_mul" | "checked_div"
    )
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
        SecurityLabel::Public,
        SecurityLabel::Verified,
        SecurityLabel::Untrusted,
        SecurityLabel::Secret,
    ];

    #[test]
    fn test_lattice_partial_order_and_monotonicity() {
        // Reflexivity, antisymmetry, and transitivity over all 4 labels.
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
                    // Associativity of join and meet.
                    assert_eq!(a.join(b).join(c), a.join(b.join(c)));
                    assert_eq!(a.meet(b).meet(c), a.meet(b.meet(c)));
                }
            }
        }

        // Monotonicity of join: a <= a2 && b <= b2 => join(a, b) <= join(a2, b2).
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

        // Key domain invariants.
        assert!(SecurityLabel::Public.flows_to(SecurityLabel::Verified));
        assert!(!SecurityLabel::Untrusted.flows_to(SecurityLabel::Verified));
        assert!(!SecurityLabel::Untrusted.flows_to(SecurityLabel::Public));
        assert!(!SecurityLabel::Secret.flows_to(SecurityLabel::Public));
        assert!(!SecurityLabel::Secret.flows_to(SecurityLabel::Verified));
        assert!(!SecurityLabel::Secret.flows_to(SecurityLabel::Untrusted));
        assert_eq!(
            SecurityLabel::Verified.join(SecurityLabel::Untrusted),
            SecurityLabel::Untrusted
        );
        assert_eq!(
            SecurityLabel::Untrusted.join(SecurityLabel::Secret),
            SecurityLabel::Secret
        );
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
            analyzer.bind("api_key", SecurityLabel::Secret);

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
        analyzer.bind("master_key", SecurityLabel::Secret);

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
                declared_return: SecurityLabel::Public,
                span: SourceSpan::new(3, 1),
            },
        ];

        let res = analyzer.analyze_block(&stmts);
        assert!(res.is_err());
        assert_eq!(analyzer.label_of("laundered"), Some(SecurityLabel::Secret));
        assert!(analyzer.has_code(CODE_SECRET_LEAK));
    }

    #[test]
    fn test_rejects_secret_timing_branches_and_array_index() {
        // 1. Secret in `when` condition
        let mut a_when = IfcCtAnalyzer::new();
        a_when.bind("secret_bit", SecurityLabel::Secret);
        let res_when = a_when.analyze_block(&[IfcStmt::When {
            cond: IfcExpr::Var("secret_bit".to_owned()),
            then_body: vec![],
            else_body: vec![],
            span: SourceSpan::new(10, 2),
        }]);
        assert!(res_when.is_err());
        assert!(a_when.has_violation(IfcCtViolationKind::TimingBranch));
        assert!(a_when.has_code(CODE_TIMING_BRANCH));

        // 2. Secret in `match` scrutinee
        let mut a_match = IfcCtAnalyzer::new();
        a_match.bind("secret_tag", SecurityLabel::Secret);
        let res_match = a_match.analyze_block(&[IfcStmt::Match {
            scrutinee: IfcExpr::Var("secret_tag".to_owned()),
            arms: vec![vec![], vec![]],
            span: SourceSpan::new(20, 2),
        }]);
        assert!(res_match.is_err());
        assert!(a_match.has_code(CODE_TIMING_BRANCH));

        // 3. Secret in loop condition
        let mut a_loop = IfcCtAnalyzer::new();
        a_loop.bind("secret_rounds", SecurityLabel::Secret);
        let res_loop = a_loop.analyze_block(&[IfcStmt::Loop {
            cond: IfcExpr::Var("secret_rounds".to_owned()),
            body: vec![],
            span: SourceSpan::new(30, 2),
        }]);
        assert!(res_loop.is_err());
        assert!(a_loop.has_code(CODE_TIMING_BRANCH));

        // 4. Secret as array index (cache-timing side channel)
        let mut a_idx = IfcCtAnalyzer::new();
        a_idx.bind("sbox", SecurityLabel::Public);
        a_idx.bind("secret_byte", SecurityLabel::Secret);
        let res_idx = a_idx.analyze_block(&[IfcStmt::Let {
            name: "out".to_owned(),
            declared: Some(SecurityLabel::Secret),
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
        analyzer.bind("expected_mac", SecurityLabel::Secret);
        analyzer.bind("actual_mac", SecurityLabel::Secret);
        analyzer.bind("fallback_key", SecurityLabel::Secret);

        let stmts = vec![
            IfcStmt::Let {
                name: "eq_flag".to_owned(),
                declared: Some(SecurityLabel::Secret),
                value: IfcExpr::CtCompare {
                    left: Box::new(IfcExpr::Var("expected_mac".to_owned())),
                    right: Box::new(IfcExpr::Var("actual_mac".to_owned())),
                },
                span: SourceSpan::new(5, 1),
            },
            IfcStmt::Let {
                name: "selected".to_owned(),
                declared: Some(SecurityLabel::Secret),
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
        assert_eq!(analyzer.label_of("selected"), Some(SecurityLabel::Secret));
    }

    #[test]
    fn test_rejects_untrusted_flowing_to_zone_a_arithmetic_storage_and_network() {
        let restricted_sinks = [
            SinkKind::ZoneAInvariant,
            SinkKind::Arithmetic,
            SinkKind::Storage,
            SinkKind::Network,
        ];

        for (idx, sink) in restricted_sinks.iter().enumerate() {
            let mut analyzer = IfcCtAnalyzer::new();
            analyzer.bind("raw_amount", SecurityLabel::Untrusted);

            let res = analyzer.analyze_block(&[IfcStmt::EmitSink {
                sink: *sink,
                expr: IfcExpr::Var("raw_amount".to_owned()),
                span: SourceSpan::new((idx as u32) + 50, 4),
            }]);
            assert!(res.is_err(), "sink {:?} must reject Untrusted<T>", sink);
            assert!(analyzer.has_violation(IfcCtViolationKind::UntrustedSink));
            assert!(analyzer.has_code(CODE_UNTRUSTED_SINK));
        }

        // Also test inline arithmetic binary expression with Untrusted operand.
        let mut arith_analyzer = IfcCtAnalyzer::new();
        arith_analyzer.bind("balance", SecurityLabel::Verified);
        arith_analyzer.bind("raw_delta", SecurityLabel::Untrusted);
        let res = arith_analyzer.analyze_block(&[IfcStmt::ExprStmt {
            expr: IfcExpr::Binary {
                op: "checked_add".to_owned(),
                left: Box::new(IfcExpr::Var("balance".to_owned())),
                right: Box::new(IfcExpr::Var("raw_delta".to_owned())),
                span: SourceSpan::new(60, 8),
            },
            span: SourceSpan::new(60, 1),
        }]);
        assert!(res.is_err());
        assert!(arith_analyzer.has_code(CODE_UNTRUSTED_SINK));
    }

    #[test]
    fn test_allows_verify_sanitized_untrusted_into_all_sinks_and_rejects_non_verify_helper() {
        // Non-`verify_*` helper must NOT sanitize `Untrusted`.
        let mut fake = IfcCtAnalyzer::new();
        fake.bind("raw_payload", SecurityLabel::Untrusted);
        let res_fake = fake.analyze_block(&[
            IfcStmt::Let {
                name: "trimmed".to_owned(),
                declared: None,
                value: IfcExpr::SanitizeCall {
                    verifier: "trim_whitespace".to_owned(),
                    arg: Box::new(IfcExpr::Var("raw_payload".to_owned())),
                    span: SourceSpan::new(70, 1),
                },
                span: SourceSpan::new(70, 1),
            },
            IfcStmt::EmitSink {
                sink: SinkKind::Storage,
                expr: IfcExpr::Var("trimmed".to_owned()),
                span: SourceSpan::new(71, 1),
            },
        ]);
        assert!(res_fake.is_err());
        assert_eq!(fake.label_of("trimmed"), Some(SecurityLabel::Untrusted));
        assert!(fake.has_code(CODE_UNTRUSTED_SINK));

        // Compliant `verify_*` sanitization promotes `Untrusted` -> `Verified` and passes all sinks.
        let mut ok_analyzer = IfcCtAnalyzer::new();
        ok_analyzer.bind("raw_transfer", SecurityLabel::Untrusted);
        ok_analyzer.bind("ledger_balance", SecurityLabel::Verified);

        let stmts = vec![
            IfcStmt::Let {
                name: "verified_amount".to_owned(),
                declared: Some(SecurityLabel::Verified),
                value: IfcExpr::SanitizeCall {
                    verifier: "verify_transfer_amount".to_owned(),
                    arg: Box::new(IfcExpr::Var("raw_transfer".to_owned())),
                    span: SourceSpan::new(80, 1),
                },
                span: SourceSpan::new(80, 1),
            },
            IfcStmt::Let {
                name: "new_balance".to_owned(),
                declared: Some(SecurityLabel::Verified),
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
            Some(SecurityLabel::Verified)
        );
        assert_eq!(
            ok_analyzer.label_of("new_balance"),
            Some(SecurityLabel::Verified)
        );
    }
}
