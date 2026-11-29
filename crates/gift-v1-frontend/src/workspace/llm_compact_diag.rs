// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! Gift Unified Diagnostics, 8-Prefix Error Taxonomy, MARCO MUS Conflict Core Finder,
//! `--llm-compact` low-token formatter, and structured JSON emitter (Rust 2024, pure `std`).

#[cfg(test)]
use crate::diagnostic_catalog_ssot::ERR_E_INV_CONFLICT_MUS;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const ERR_DOMAIN_E_SYN: &str = "E-SYN";
const ERR_DOMAIN_E_TYP: &str = "E-TYP";
const ERR_DOMAIN_E_PAR: &str = "E-PAR";
const ERR_DOMAIN_E_EFF: &str = "E-EFF";
const ERR_DOMAIN_E_REC: &str = "E-REC";
const ERR_DOMAIN_E_INV: &str = "E-INV";
const ERR_DOMAIN_E_SEC: &str = "E-SEC";
const ERR_DOMAIN_E_VER: &str = "E-VER";
#[cfg(test)]
const ERR_E_FOO_BAR: &str = "E-FOO-BAR";

/// 8-prefix canonical error taxonomy for the Gift compiler and verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagDomain {
    /// Syntax, lexer, and parser diagnostics (`E-SYN`).
    Syn,
    /// Type system, exhaustiveness, and divergence diagnostics (`E-TYP`).
    Typ,
    /// Pure-value paradigm, zero-mut-receiver, and MVS-2A diagnostics (`E-PAR`).
    Par,
    /// Effect row, handler, and capability diagnostics (`E-EFF`).
    Eff,
    /// Record layout, recursion, and ownership diagnostics (`E-REC`).
    Rec,
    /// Invariant (`always`/`keep`/`never`) contract and MUS diagnostics (`E-INV`).
    Inv,
    /// Security, taint, secret, and zone-seam diagnostics (`E-SEC`).
    Sec,
    /// Verification, bounded termination, and proof diagnostics (`E-VER`).
    Ver,
}

impl DiagDomain {
    pub const ALL: [DiagDomain; 8] = [
        DiagDomain::Syn,
        DiagDomain::Typ,
        DiagDomain::Par,
        DiagDomain::Eff,
        DiagDomain::Rec,
        DiagDomain::Inv,
        DiagDomain::Sec,
        DiagDomain::Ver,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            DiagDomain::Syn => ERR_DOMAIN_E_SYN,
            DiagDomain::Typ => ERR_DOMAIN_E_TYP,
            DiagDomain::Par => ERR_DOMAIN_E_PAR,
            DiagDomain::Eff => ERR_DOMAIN_E_EFF,
            DiagDomain::Rec => ERR_DOMAIN_E_REC,
            DiagDomain::Inv => ERR_DOMAIN_E_INV,
            DiagDomain::Sec => ERR_DOMAIN_E_SEC,
            DiagDomain::Ver => ERR_DOMAIN_E_VER,
        }
    }

    pub fn from_prefix(prefix: &str) -> Option<Self> {
        match prefix {
            ERR_DOMAIN_E_SYN => Some(DiagDomain::Syn),
            ERR_DOMAIN_E_TYP => Some(DiagDomain::Typ),
            ERR_DOMAIN_E_PAR => Some(DiagDomain::Par),
            ERR_DOMAIN_E_EFF => Some(DiagDomain::Eff),
            ERR_DOMAIN_E_REC => Some(DiagDomain::Rec),
            ERR_DOMAIN_E_INV => Some(DiagDomain::Inv),
            ERR_DOMAIN_E_SEC => Some(DiagDomain::Sec),
            ERR_DOMAIN_E_VER => Some(DiagDomain::Ver),
            _ => None,
        }
    }
}

impl fmt::Display for DiagDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.prefix())
    }
}

/// Canonical error code of the form `E-<DOMAIN>-<SLUG>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ErrorCode {
    pub domain: DiagDomain,
    pub slug: String,
}

impl ErrorCode {
    pub fn new(domain: DiagDomain, slug: impl Into<String>) -> Self {
        let slug = slug.into();
        debug_assert!(
            !slug.is_empty()
                && slug
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-'),
            "ErrorCode slug must be non-empty uppercase ASCII/digits/hyphens: {slug}"
        );
        Self { domain, slug }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        if raw.len() < 7 || !raw.starts_with("E-") {
            return None;
        }
        let prefix = &raw[..5];
        if raw.as_bytes().get(5) != Some(&b'-') {
            return None;
        }
        let domain = DiagDomain::from_prefix(prefix)?;
        let slug = &raw[6..];
        if slug.is_empty()
            || !slug
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        {
            return None;
        }
        Some(Self {
            domain,
            slug: slug.to_string(),
        })
    }

    pub fn full_code(&self) -> String {
        format!("{}-{}", self.domain.prefix(), self.slug)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.domain.prefix(), self.slug)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }

    pub const fn compact_tag(self) -> &'static str {
        match self {
            Severity::Error => "E",
            Severity::Warning => "W",
            Severity::Note => "N",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceSpan {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl SourceSpan {
    pub fn new(file: impl Into<String>, line: u32, col: u32, end_line: u32, end_col: u32) -> Self {
        Self {
            file: file.into(),
            line,
            col,
            end_line,
            end_col,
        }
    }

    pub fn point(file: impl Into<String>, line: u32, col: u32) -> Self {
        Self::new(file, line, col, line, col)
    }

    pub fn compact_loc(&self) -> String {
        format!("{}:{}:{}", self.file, self.line, self.col)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixHint {
    pub summary: String,
    pub replacement: Option<String>,
    pub span: Option<SourceSpan>,
}

impl FixHint {
    pub fn new(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            replacement: None,
            span: None,
        }
    }

    pub fn with_replacement(mut self, replacement: impl Into<String>, span: SourceSpan) -> Self {
        self.replacement = Some(replacement.into());
        self.span = Some(span);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictCore {
    pub mus_index: usize,
    pub clause_ids: Vec<String>,
    pub summary: String,
}

/// Unified diagnostic record shared across Gift frontend, paradigm checker, and invariant verifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedDiagnostic {
    pub code: ErrorCode,
    pub severity: Severity,
    pub span: SourceSpan,
    pub message: String,
    pub symbol: Option<String>,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub fix_hint: Option<FixHint>,
    pub mus_cores: Vec<ConflictCore>,
    pub related_spans: Vec<(SourceSpan, String)>,
}

impl UnifiedDiagnostic {
    pub fn error(
        domain: DiagDomain,
        slug: impl Into<String>,
        span: SourceSpan,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: ErrorCode::new(domain, slug),
            severity: Severity::Error,
            span,
            message: message.into(),
            symbol: None,
            expected: None,
            actual: None,
            fix_hint: None,
            mus_cores: Vec::new(),
            related_spans: Vec::new(),
        }
    }

    pub fn warning(
        domain: DiagDomain,
        slug: impl Into<String>,
        span: SourceSpan,
        message: impl Into<String>,
    ) -> Self {
        let mut diag = Self::error(domain, slug, span, message);
        diag.severity = Severity::Warning;
        diag
    }

    pub fn with_symbol(mut self, symbol: impl Into<String>) -> Self {
        self.symbol = Some(symbol.into());
        self
    }

    pub fn with_expected_actual(
        mut self,
        expected: impl Into<String>,
        actual: impl Into<String>,
    ) -> Self {
        self.expected = Some(expected.into());
        self.actual = Some(actual.into());
        self
    }

    pub fn with_fix(mut self, fix: FixHint) -> Self {
        self.fix_hint = Some(fix);
        self
    }

    pub fn with_mus_core(mut self, core: ConflictCore) -> Self {
        self.mus_cores.push(core);
        self
    }

    pub fn with_related(mut self, span: SourceSpan, label: impl Into<String>) -> Self {
        self.related_spans.push((span, label.into()));
        self
    }

    /// Formats this diagnostic in `--llm-compact` ultra-low-token single-line format:
    /// `<CODE>@<file>:<line>:<col>[|sev=W][|sym=...][|exp=...][|got=...][|mus=...]|msg=...[|fix=...]`
    pub fn format_llm_compact(&self) -> String {
        let mut out = format!("{}@{}", self.code, self.span.compact_loc());
        if self.severity != Severity::Error {
            out.push_str("|sev=");
            out.push_str(self.severity.compact_tag());
        }
        if let Some(sym) = &self.symbol {
            out.push_str("|sym=");
            out.push_str(&sanitize_compact_field(sym));
        }
        if let Some(exp) = &self.expected {
            out.push_str("|exp=");
            out.push_str(&sanitize_compact_field(exp));
        }
        if let Some(act) = &self.actual {
            out.push_str("|got=");
            out.push_str(&sanitize_compact_field(act));
        }
        if !self.mus_cores.is_empty() {
            let cores: Vec<String> = self
                .mus_cores
                .iter()
                .map(|c| format!("[{}]", c.clause_ids.join(",")))
                .collect();
            out.push_str("|mus=");
            out.push_str(&cores.join(";"));
        }
        out.push_str("|msg=");
        out.push_str(&sanitize_compact_field(&self.message));
        if let Some(fix) = &self.fix_hint {
            out.push_str("|fix=");
            let text = fix.replacement.as_deref().unwrap_or(&fix.summary);
            out.push_str(&sanitize_compact_field(text));
        }
        out
    }

    /// Formats this diagnostic as an RFC 8259 compliant JSON object.
    pub fn format_json(&self) -> String {
        let mut buf = String::with_capacity(256);
        buf.push('{');
        push_json_kv_str(&mut buf, "code", &self.code.full_code(), true);
        push_json_kv_str(&mut buf, "domain", self.code.domain.prefix(), false);
        push_json_kv_str(&mut buf, "severity", self.severity.as_str(), false);

        buf.push_str(",\"span\":");
        push_json_span(&mut buf, &self.span);

        push_json_kv_str(&mut buf, "message", &self.message, false);
        push_json_kv_opt_str(&mut buf, "symbol", self.symbol.as_deref());
        push_json_kv_opt_str(&mut buf, "expected", self.expected.as_deref());
        push_json_kv_opt_str(&mut buf, "actual", self.actual.as_deref());

        buf.push_str(",\"fix_hint\":");
        if let Some(fix) = &self.fix_hint {
            buf.push('{');
            push_json_kv_str(&mut buf, "summary", &fix.summary, true);
            push_json_kv_opt_str(&mut buf, "replacement", fix.replacement.as_deref());
            buf.push_str(",\"span\":");
            if let Some(sp) = &fix.span {
                push_json_span(&mut buf, sp);
            } else {
                buf.push_str("null");
            }
            buf.push('}');
        } else {
            buf.push_str("null");
        }

        buf.push_str(",\"mus_cores\":[");
        for (idx, core) in self.mus_cores.iter().enumerate() {
            if idx > 0 {
                buf.push(',');
            }
            buf.push('{');
            buf.push_str(&format!(
                "\"mus_index\":{},\"clause_ids\":[",
                core.mus_index
            ));
            for (c_idx, cid) in core.clause_ids.iter().enumerate() {
                if c_idx > 0 {
                    buf.push(',');
                }
                push_json_str(&mut buf, cid);
            }
            buf.push(']');
            push_json_kv_str(&mut buf, "summary", &core.summary, false);
            buf.push('}');
        }
        buf.push(']');

        buf.push_str(",\"related_spans\":[");
        for (idx, (sp, label)) in self.related_spans.iter().enumerate() {
            if idx > 0 {
                buf.push(',');
            }
            buf.push_str("{\"span\":");
            push_json_span(&mut buf, sp);
            push_json_kv_str(&mut buf, "label", label, false);
            buf.push('}');
        }
        buf.push(']');

        buf.push('}');
        buf
    }
}

/// Output mode selector for CLI (`--llm-compact` vs `--format json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagOutputFormat {
    LlmCompact,
    Json,
}

/// Renders a batch of `UnifiedDiagnostic`s in the requested format.
pub fn render_diagnostics(diags: &[UnifiedDiagnostic], format: DiagOutputFormat) -> String {
    match format {
        DiagOutputFormat::LlmCompact => render_llm_compact_batch(diags),
        DiagOutputFormat::Json => render_json_batch(diags),
    }
}

pub fn render_llm_compact_batch(diags: &[UnifiedDiagnostic]) -> String {
    if diags.is_empty() {
        return "OK|0".to_string();
    }
    diags
        .iter()
        .map(UnifiedDiagnostic::format_llm_compact)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn render_json_batch(diags: &[UnifiedDiagnostic]) -> String {
    let error_count = diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warning_count = diags
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();

    let mut out = String::with_capacity(128 + diags.len() * 256);
    out.push_str("{\"schema\":\"gift.diag.v1\"");
    out.push_str(&format!(
        ",\"count\":{},\"error_count\":{},\"warning_count\":{},\"diagnostics\":[",
        diags.len(),
        error_count,
        warning_count
    ));
    for (idx, d) in diags.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&d.format_json());
    }
    out.push_str("]}");
    out
}

/// Rough token estimate (ceil(chars / 4)) useful for verifying `--llm-compact` budgets.
pub fn estimate_token_count(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

fn sanitize_compact_field(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            '|' => '/',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn push_json_str(buf: &mut String, s: &str) {
    buf.push('"');
    for ch in s.chars() {
        match ch {
            '"' => buf.push_str("\\\""),
            '\\' => buf.push_str("\\\\"),
            '\n' => buf.push_str("\\n"),
            '\r' => buf.push_str("\\r"),
            '\t' => buf.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                buf.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => buf.push(c),
        }
    }
    buf.push('"');
}

fn push_json_kv_str(buf: &mut String, key: &str, val: &str, first: bool) {
    if !first {
        buf.push(',');
    }
    push_json_str(buf, key);
    buf.push(':');
    push_json_str(buf, val);
}

fn push_json_kv_opt_str(buf: &mut String, key: &str, val: Option<&str>) {
    buf.push(',');
    push_json_str(buf, key);
    buf.push(':');
    match val {
        Some(v) => push_json_str(buf, v),
        None => buf.push_str("null"),
    }
}

fn push_json_span(buf: &mut String, span: &SourceSpan) {
    buf.push('{');
    push_json_kv_str(buf, "file", &span.file, true);
    buf.push_str(&format!(
        ",\"line\":{},\"col\":{},\"end_line\":{},\"end_col\":{}",
        span.line, span.col, span.end_line, span.end_col
    ));
    buf.push('}');
}

// ============================================================================
// MARCO MUS (Minimal Unsatisfiable Subset) Engine for `always`/`keep`/`never`
// ============================================================================

/// Gift contract clause kind participating in invariant consistency verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InvariantKind {
    /// `always P`: state invariant holding across every transition.
    Always,
    /// `keep P`: frame/conservation invariant preserved across transitions.
    Keep,
    /// `never P`: forbidden state predicate (logically asserted as `Not(P)`).
    Never,
}

impl InvariantKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            InvariantKind::Always => "always",
            InvariantKind::Keep => "keep",
            InvariantKind::Never => "never",
        }
    }
}

impl fmt::Display for InvariantKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CmpOp {
    Le,
    Lt,
    Ge,
    Gt,
    Eq,
    Ne,
}

impl CmpOp {
    pub const fn negate(self) -> Self {
        match self {
            CmpOp::Le => CmpOp::Gt,
            CmpOp::Lt => CmpOp::Ge,
            CmpOp::Ge => CmpOp::Lt,
            CmpOp::Gt => CmpOp::Le,
            CmpOp::Eq => CmpOp::Ne,
            CmpOp::Ne => CmpOp::Eq,
        }
    }
}

/// Linear integer expression: `sum(coeff * var) + constant`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinearExpr {
    pub terms: BTreeMap<String, i128>,
    pub constant: i128,
}

impl LinearExpr {
    pub fn var(name: impl Into<String>) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(name.into(), 1);
        Self { terms, constant: 0 }
    }

    pub fn from_terms(
        terms: impl IntoIterator<Item = (impl Into<String>, i128)>,
        constant: i128,
    ) -> Self {
        let mut map = BTreeMap::new();
        for (k, v) in terms {
            let entry = map.entry(k.into()).or_insert(0);
            *entry += v;
        }
        map.retain(|_, v| *v != 0);
        Self {
            terms: map,
            constant,
        }
    }
}

/// Decidable propositional + linear integer constraint AST for Gift invariants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstraintExpr {
    True,
    False,
    BoolVar(String),
    Not(Box<ConstraintExpr>),
    And(Vec<ConstraintExpr>),
    Or(Vec<ConstraintExpr>),
    Implies(Box<ConstraintExpr>, Box<ConstraintExpr>),
    Cmp {
        lhs: LinearExpr,
        op: CmpOp,
        rhs: i128,
    },
}

impl ConstraintExpr {
    pub fn cmp_var(var: impl Into<String>, op: CmpOp, rhs: i128) -> Self {
        Self::Cmp {
            lhs: LinearExpr::var(var),
            op,
            rhs,
        }
    }

    pub fn implies(ante: ConstraintExpr, cons: ConstraintExpr) -> Self {
        Self::Implies(Box::new(ante), Box::new(cons))
    }

    pub fn negated(self) -> Self {
        Self::Not(Box::new(self))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantClause {
    pub id: String,
    pub kind: InvariantKind,
    pub span: SourceSpan,
    pub expr: ConstraintExpr,
    pub raw_text: String,
}

impl InvariantClause {
    pub fn new(
        id: impl Into<String>,
        kind: InvariantKind,
        span: SourceSpan,
        expr: ConstraintExpr,
        raw_text: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            span,
            expr,
            raw_text: raw_text.into(),
        }
    }

    /// Returns the effective logical formula (`never P` becomes `Not(P)`).
    pub fn effective_expr(&self) -> ConstraintExpr {
        match self.kind {
            InvariantKind::Always | InvariantKind::Keep => self.expr.clone(),
            InvariantKind::Never => ConstraintExpr::Not(Box::new(self.expr.clone())),
        }
    }
}

/// Pluggable satisfiability oracle for MARCO (default: pure-`std` `LinearBoolOracle`).
pub trait SatOracle {
    fn is_sat(&self, clauses: &[InvariantClause], subset: &[usize]) -> bool;
}

/// Pure-`std` satisfiability oracle combining NNF + DPLL with exact integer-tightened
/// Fourier-Motzkin linear inequality elimination.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinearBoolOracle;

#[derive(Debug, Clone, PartialEq, Eq)]
struct LinearIneq {
    /// Represents `sum(coeff * var) <= rhs`.
    coeffs: BTreeMap<String, i128>,
    rhs: i128,
}

impl LinearIneq {
    fn normalize(mut coeffs: BTreeMap<String, i128>, rhs: i128) -> Self {
        coeffs.retain(|_, v| *v != 0);
        if coeffs.is_empty() {
            return Self { coeffs, rhs };
        }
        let mut g = 0_i128;
        for &c in coeffs.values() {
            g = gcd_i128(g, c.abs());
        }
        if g > 1 {
            for v in coeffs.values_mut() {
                *v /= g;
            }
            // Integer tightening: for g > 0, sum(g*a_i*x_i) <= rhs <=> sum(a_i*x_i) <= floor(rhs / g).
            let tightened_rhs = rhs.div_euclid(g);
            Self {
                coeffs,
                rhs: tightened_rhs,
            }
        } else {
            Self { coeffs, rhs }
        }
    }
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn to_nnf(expr: &ConstraintExpr, negated: bool) -> ConstraintExpr {
    match (expr, negated) {
        (ConstraintExpr::True, false) | (ConstraintExpr::False, true) => ConstraintExpr::True,
        (ConstraintExpr::False, false) | (ConstraintExpr::True, true) => ConstraintExpr::False,
        (ConstraintExpr::BoolVar(v), false) => ConstraintExpr::BoolVar(v.clone()),
        (ConstraintExpr::BoolVar(v), true) => {
            ConstraintExpr::Not(Box::new(ConstraintExpr::BoolVar(v.clone())))
        }
        (ConstraintExpr::Not(inner), neg) => to_nnf(inner, !neg),
        (ConstraintExpr::And(xs), false) => {
            ConstraintExpr::And(xs.iter().map(|e| to_nnf(e, false)).collect())
        }
        (ConstraintExpr::And(xs), true) => {
            ConstraintExpr::Or(xs.iter().map(|e| to_nnf(e, true)).collect())
        }
        (ConstraintExpr::Or(xs), false) => {
            ConstraintExpr::Or(xs.iter().map(|e| to_nnf(e, false)).collect())
        }
        (ConstraintExpr::Or(xs), true) => {
            ConstraintExpr::And(xs.iter().map(|e| to_nnf(e, true)).collect())
        }
        (ConstraintExpr::Implies(a, b), false) => {
            ConstraintExpr::Or(vec![to_nnf(a, true), to_nnf(b, false)])
        }
        (ConstraintExpr::Implies(a, b), true) => {
            ConstraintExpr::And(vec![to_nnf(a, false), to_nnf(b, true)])
        }
        (ConstraintExpr::Cmp { lhs, op, rhs }, neg) => {
            let eff_op = if neg { op.negate() } else { *op };
            if eff_op == CmpOp::Ne {
                ConstraintExpr::Or(vec![
                    ConstraintExpr::Cmp {
                        lhs: lhs.clone(),
                        op: CmpOp::Lt,
                        rhs: *rhs,
                    },
                    ConstraintExpr::Cmp {
                        lhs: lhs.clone(),
                        op: CmpOp::Gt,
                        rhs: *rhs,
                    },
                ])
            } else {
                ConstraintExpr::Cmp {
                    lhs: lhs.clone(),
                    op: eff_op,
                    rhs: *rhs,
                }
            }
        }
    }
}

fn cmp_to_ineqs(lhs: &LinearExpr, op: CmpOp, rhs: i128) -> Vec<LinearIneq> {
    let eff_rhs = rhs - lhs.constant;
    let pos = lhs.terms.clone();
    let neg: BTreeMap<String, i128> = lhs.terms.iter().map(|(k, &v)| (k.clone(), -v)).collect();
    match op {
        CmpOp::Le => vec![LinearIneq::normalize(pos, eff_rhs)],
        CmpOp::Lt => vec![LinearIneq::normalize(pos, eff_rhs - 1)],
        CmpOp::Ge => vec![LinearIneq::normalize(neg, -eff_rhs)],
        CmpOp::Gt => vec![LinearIneq::normalize(neg, -(eff_rhs + 1))],
        CmpOp::Eq => vec![
            LinearIneq::normalize(pos, eff_rhs),
            LinearIneq::normalize(neg, -eff_rhs),
        ],
        CmpOp::Ne => Vec::new(),
    }
}

fn check_linear_conjunction(ineqs: &[LinearIneq]) -> bool {
    let mut current: BTreeMap<BTreeMap<String, i128>, i128> = BTreeMap::new();
    for ineq in ineqs {
        if ineq.coeffs.is_empty() {
            if ineq.rhs < 0 {
                return false;
            }
            continue;
        }
        current
            .entry(ineq.coeffs.clone())
            .and_modify(|r| {
                if ineq.rhs < *r {
                    *r = ineq.rhs;
                }
            })
            .or_insert(ineq.rhs);
    }

    loop {
        // Collect all remaining variables and pick the one minimizing pos * neg pairs.
        let mut stats: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for coeffs in current.keys() {
            for (var, &c) in coeffs {
                let entry = stats.entry(var.clone()).or_insert((0, 0));
                if c > 0 {
                    entry.0 += 1;
                } else if c < 0 {
                    entry.1 += 1;
                }
            }
        }
        let Some((elim_var, _)) = stats.into_iter().min_by_key(|(_, (p, n))| (p * n, p + n)) else {
            return true;
        };

        let mut pos: Vec<(i128, BTreeMap<String, i128>, i128)> = Vec::new();
        let mut neg: Vec<(i128, BTreeMap<String, i128>, i128)> = Vec::new();
        let mut next: BTreeMap<BTreeMap<String, i128>, i128> = BTreeMap::new();

        for (mut coeffs, rhs) in current {
            if let Some(c) = coeffs.remove(&elim_var) {
                if c > 0 {
                    pos.push((c, coeffs, rhs));
                } else if c < 0 {
                    neg.push((-c, coeffs, rhs));
                }
            } else {
                next.entry(coeffs)
                    .and_modify(|r| {
                        if rhs < *r {
                            *r = rhs;
                        }
                    })
                    .or_insert(rhs);
            }
        }

        for (cp, rp, bp) in &pos {
            for (cn, rn, bn) in &neg {
                let g = gcd_i128(*cp, *cn);
                let mp = *cn / g;
                let mn = *cp / g;
                let mut combined: BTreeMap<String, i128> = BTreeMap::new();
                for (k, &v) in rp {
                    *combined.entry(k.clone()).or_insert(0) += v.saturating_mul(mp);
                }
                for (k, &v) in rn {
                    *combined.entry(k.clone()).or_insert(0) += v.saturating_mul(mn);
                }
                let combined_rhs = bp.saturating_mul(mp).saturating_add(bn.saturating_mul(mn));
                let norm = LinearIneq::normalize(combined, combined_rhs);
                if norm.coeffs.is_empty() {
                    if norm.rhs < 0 {
                        return false;
                    }
                    continue;
                }
                next.entry(norm.coeffs)
                    .and_modify(|r| {
                        if norm.rhs < *r {
                            *r = norm.rhs;
                        }
                    })
                    .or_insert(norm.rhs);
            }
        }
        current = next;
    }
}

#[derive(Default, Clone)]
struct OracleState {
    bools: BTreeMap<String, bool>,
    ineqs: Vec<LinearIneq>,
    disjunctions: Vec<Vec<ConstraintExpr>>,
}

impl OracleState {
    fn add_nnf(&mut self, expr: &ConstraintExpr) -> bool {
        match expr {
            ConstraintExpr::True => true,
            ConstraintExpr::False => false,
            ConstraintExpr::BoolVar(v) => match self.bools.get(v) {
                Some(&false) => false,
                _ => {
                    self.bools.insert(v.clone(), true);
                    true
                }
            },
            ConstraintExpr::Not(inner) => match inner.as_ref() {
                ConstraintExpr::BoolVar(v) => match self.bools.get(v) {
                    Some(&true) => false,
                    _ => {
                        self.bools.insert(v.clone(), false);
                        true
                    }
                },
                other => {
                    let normalized = to_nnf(other, true);
                    self.add_nnf(&normalized)
                }
            },
            ConstraintExpr::And(xs) => {
                for x in xs {
                    if !self.add_nnf(x) {
                        return false;
                    }
                }
                true
            }
            ConstraintExpr::Or(xs) => {
                if xs.is_empty() {
                    return false;
                }
                self.disjunctions.push(xs.clone());
                true
            }
            ConstraintExpr::Cmp {
                lhs,
                op: CmpOp::Ne,
                rhs,
            } => {
                self.disjunctions.push(vec![
                    ConstraintExpr::Cmp {
                        lhs: lhs.clone(),
                        op: CmpOp::Lt,
                        rhs: *rhs,
                    },
                    ConstraintExpr::Cmp {
                        lhs: lhs.clone(),
                        op: CmpOp::Gt,
                        rhs: *rhs,
                    },
                ]);
                true
            }
            ConstraintExpr::Cmp { lhs, op, rhs } => {
                self.ineqs.extend(cmp_to_ineqs(lhs, *op, *rhs));
                true
            }
            ConstraintExpr::Implies(a, b) => {
                let normalized = to_nnf(&ConstraintExpr::Implies(a.clone(), b.clone()), false);
                self.add_nnf(&normalized)
            }
        }
    }

    fn solve(mut self) -> bool {
        if !check_linear_conjunction(&self.ineqs) {
            return false;
        }
        let Some(disj) = self.disjunctions.pop() else {
            return true;
        };
        for branch in disj {
            let mut next = self.clone();
            if next.add_nnf(&branch) && next.solve() {
                return true;
            }
        }
        false
    }
}

impl SatOracle for LinearBoolOracle {
    fn is_sat(&self, clauses: &[InvariantClause], subset: &[usize]) -> bool {
        let mut state = OracleState::default();
        for &idx in subset {
            let nnf = to_nnf(&clauses[idx].effective_expr(), false);
            if !state.add_nnf(&nnf) {
                return false;
            }
        }
        state.solve()
    }
}

/// Propositional map solver over `N` clause selector bits used by MARCO to explore
/// the power set `2^N` without revisiting supersets of MUSes or subsets of MSSes.
struct MapSolver {
    num_vars: usize,
    cnf: Vec<Vec<i32>>,
}

impl MapSolver {
    fn new(num_vars: usize) -> Self {
        Self {
            num_vars,
            cnf: Vec::new(),
        }
    }

    /// Blocks all supersets of `mus`: `OR_{i in mus} (!s_i)`.
    fn block_up(&mut self, mus: &[usize]) {
        let clause = mus.iter().map(|&i| -((i + 1) as i32)).collect();
        self.cnf.push(clause);
    }

    /// Blocks all subsets of `mss`: `OR_{i not in mss} (s_i)`.
    fn block_down(&mut self, mss: &[usize]) {
        let set: BTreeSet<usize> = mss.iter().copied().collect();
        let clause = (0..self.num_vars)
            .filter(|i| !set.contains(i))
            .map(|i| (i + 1) as i32)
            .collect();
        self.cnf.push(clause);
    }

    /// Finds an unexplored seed subset, biasing toward maximal seeds (`true` first).
    fn next_seed(&self) -> Option<Vec<usize>> {
        let mut assign = vec![None; self.num_vars];
        if self.dpll(&mut assign) {
            let seed = assign
                .iter()
                .enumerate()
                .filter_map(|(i, v)| if *v == Some(true) { Some(i) } else { None })
                .collect();
            Some(seed)
        } else {
            None
        }
    }

    fn dpll(&self, assign: &mut [Option<bool>]) -> bool {
        // Unit propagation loop.
        let mut propagated = Vec::new();
        loop {
            let mut changed = false;
            for clause in &self.cnf {
                let mut sat = false;
                let mut unassigned_lit: Option<i32> = None;
                let mut unassigned_count = 0usize;

                for &lit in clause {
                    let var = (lit.unsigned_abs() as usize) - 1;
                    let want = lit > 0;
                    match assign[var] {
                        Some(val) if val == want => {
                            sat = true;
                            break;
                        }
                        Some(_) => {}
                        None => {
                            unassigned_lit = Some(lit);
                            unassigned_count += 1;
                        }
                    }
                }
                if sat {
                    continue;
                }
                if unassigned_count == 0 {
                    for var in propagated {
                        assign[var] = None;
                    }
                    return false;
                }
                if unassigned_count == 1
                    && let Some(lit) = unassigned_lit
                {
                    let var = (lit.unsigned_abs() as usize) - 1;
                    assign[var] = Some(lit > 0);
                    propagated.push(var);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        // Choose next unassigned variable (try `true` first for MARCO-Max seed bias).
        let Some(next_var) = assign.iter().position(Option::is_none) else {
            return true;
        };

        for candidate in [true, false] {
            assign[next_var] = Some(candidate);
            if self.dpll(assign) {
                return true;
            }
        }
        assign[next_var] = None;
        for var in propagated {
            assign[var] = None;
        }
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoResult {
    /// All discovered Minimal Unsatisfiable Subsets (indices into input clauses).
    pub muses: Vec<Vec<usize>>,
    /// All discovered Maximal Satisfiable Subsets (indices into input clauses).
    pub msses: Vec<Vec<usize>>,
    /// True if the entire power set was explored (not stopped early by `max_muses`).
    pub explored_all: bool,
}

/// MARCO MUS enumerator (Liffiton & Malik) for locating minimal conflicting invariant cores.
pub struct MarcoMusFinder<O: SatOracle = LinearBoolOracle> {
    oracle: O,
}

impl Default for MarcoMusFinder<LinearBoolOracle> {
    fn default() -> Self {
        Self::new(LinearBoolOracle)
    }
}

impl<O: SatOracle> MarcoMusFinder<O> {
    pub fn new(oracle: O) -> Self {
        Self { oracle }
    }

    pub fn find_muses(&self, clauses: &[InvariantClause], max_muses: usize) -> MarcoResult {
        if clauses.is_empty() {
            return MarcoResult {
                muses: Vec::new(),
                msses: vec![Vec::new()],
                explored_all: true,
            };
        }

        let mut map = MapSolver::new(clauses.len());
        let mut muses = Vec::new();
        let mut msses = Vec::new();
        let mut explored_all = true;

        loop {
            if muses.len() >= max_muses {
                explored_all = false;
                break;
            }
            let Some(seed) = map.next_seed() else {
                break;
            };
            if self.oracle.is_sat(clauses, &seed) {
                let mss = self.grow(clauses, seed);
                map.block_down(&mss);
                msses.push(mss);
            } else {
                let mus = self.shrink(clauses, seed);
                map.block_up(&mus);
                muses.push(mus);
            }
        }

        MarcoResult {
            muses,
            msses,
            explored_all,
        }
    }

    fn grow(&self, clauses: &[InvariantClause], mut seed: Vec<usize>) -> Vec<usize> {
        let mut in_seed: BTreeSet<usize> = seed.iter().copied().collect();
        for idx in 0..clauses.len() {
            if in_seed.contains(&idx) {
                continue;
            }
            seed.push(idx);
            if self.oracle.is_sat(clauses, &seed) {
                in_seed.insert(idx);
            } else {
                seed.pop();
            }
        }
        seed.sort_unstable();
        seed
    }

    fn shrink(&self, clauses: &[InvariantClause], mut seed: Vec<usize>) -> Vec<usize> {
        seed.sort_unstable();
        let mut i = 0;
        while i < seed.len() {
            let removed = seed.remove(i);
            if self.oracle.is_sat(clauses, &seed) {
                // Necessary for unsatisfiability: put it back.
                seed.insert(i, removed);
                i += 1;
            }
        }
        seed
    }
}

/// Runs MARCO MUS analysis over a set of `always`/`keep`/`never` invariants and converts
/// every minimal unsatisfiable subset into an `E-INV-CONFLICT-MUS` `UnifiedDiagnostic`.
pub fn diagnose_invariant_conflicts(
    clauses: &[InvariantClause],
    max_muses: usize,
) -> Vec<UnifiedDiagnostic> {
    let finder = MarcoMusFinder::default();
    let result = finder.find_muses(clauses, max_muses);
    let mut diags = Vec::with_capacity(result.muses.len());

    for (mus_idx, mus) in result.muses.iter().enumerate() {
        if mus.is_empty() {
            continue;
        }
        let primary = &clauses[mus[0]];
        let clause_ids: Vec<String> = mus.iter().map(|&i| clauses[i].id.clone()).collect();
        let clause_descs: Vec<String> = mus
            .iter()
            .map(|&i| format!("{}({})", clauses[i].kind, clauses[i].raw_text))
            .collect();

        let summary = format!(
            "minimal conflicting invariants: {}",
            clause_descs.join(" & ")
        );
        let mut diag = UnifiedDiagnostic::error(
            DiagDomain::Inv,
            "CONFLICT-MUS",
            primary.span.clone(),
            format!(
                "unsatisfiable invariant core ({} clauses): {}",
                mus.len(),
                clause_ids.join(", ")
            ),
        )
        .with_mus_core(ConflictCore {
            mus_index: mus_idx,
            clause_ids: clause_ids.clone(),
            summary,
        })
        .with_fix(FixHint::new(format!(
            "relax or remove at least one clause in [{}]",
            clause_ids.join(", ")
        )));

        for &idx in &mus[1..] {
            let c = &clauses[idx];
            diag = diag.with_related(
                c.span.clone(),
                format!("conflicts via {} `{}` ({})", c.kind, c.raw_text, c.id),
            );
        }
        diags.push(diag);
    }

    diags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_error_prefixes_roundtrip() {
        let expected = [
            (ERR_DOMAIN_E_SYN, DiagDomain::Syn),
            (ERR_DOMAIN_E_TYP, DiagDomain::Typ),
            (ERR_DOMAIN_E_PAR, DiagDomain::Par),
            (ERR_DOMAIN_E_EFF, DiagDomain::Eff),
            (ERR_DOMAIN_E_REC, DiagDomain::Rec),
            (ERR_DOMAIN_E_INV, DiagDomain::Inv),
            (ERR_DOMAIN_E_SEC, DiagDomain::Sec),
            (ERR_DOMAIN_E_VER, DiagDomain::Ver),
        ];
        assert_eq!(DiagDomain::ALL.len(), 8);
        for (prefix, domain) in expected {
            assert_eq!(domain.prefix(), prefix);
            assert_eq!(DiagDomain::from_prefix(prefix), Some(domain));
            let code = ErrorCode::new(domain, "TEST-01");
            let full = code.full_code();
            assert_eq!(full, format!("{prefix}-TEST-01"));
            assert_eq!(ErrorCode::parse(&full), Some(code));
        }
        assert_eq!(ErrorCode::parse(ERR_E_FOO_BAR), None);
        assert_eq!(ErrorCode::parse("E-SYN-bad"), None);
    }

    #[test]
    fn marco_finds_single_minimal_conflict_excluding_noise() {
        let sp = |line| SourceSpan::point("src/ledger.gift", line, 1);
        let clauses = vec![
            InvariantClause::new(
                "inv_min_bal",
                InvariantKind::Always,
                sp(10),
                ConstraintExpr::cmp_var("balance", CmpOp::Ge, 10),
                "balance >= 10",
            ),
            InvariantClause::new(
                "inv_noise",
                InvariantKind::Keep,
                sp(11),
                ConstraintExpr::cmp_var("fee", CmpOp::Eq, 1),
                "fee == 1",
            ),
            InvariantClause::new(
                "inv_forbid_high",
                InvariantKind::Never,
                sp(12),
                ConstraintExpr::cmp_var("balance", CmpOp::Ge, 5),
                "balance >= 5",
            ),
        ];

        let res = MarcoMusFinder::default().find_muses(&clauses, 10);
        assert!(res.explored_all);
        assert_eq!(res.muses, vec![vec![0, 2]]);

        let diags = diagnose_invariant_conflicts(&clauses, 10);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code.full_code(), ERR_E_INV_CONFLICT_MUS);
        assert_eq!(
            diags[0].mus_cores[0].clause_ids,
            vec!["inv_min_bal", "inv_forbid_high"]
        );
    }

    #[test]
    fn marco_enumerates_multiple_disjoint_and_overlapping_muses() {
        let sp = |line| SourceSpan::point("src/vault.gift", line, 1);
        // Conflict 1: {0, 1} => x >= 10 AND x <= 5
        // Conflict 2: {0, 2} => x >= 10 AND never(x >= 8) (i.e. x <= 7)
        // Conflict 3: {3, 4} => locked AND !locked
        let clauses = vec![
            InvariantClause::new(
                "c0",
                InvariantKind::Always,
                sp(1),
                ConstraintExpr::cmp_var("x", CmpOp::Ge, 10),
                "x >= 10",
            ),
            InvariantClause::new(
                "c1",
                InvariantKind::Keep,
                sp(2),
                ConstraintExpr::cmp_var("x", CmpOp::Le, 5),
                "x <= 5",
            ),
            InvariantClause::new(
                "c2",
                InvariantKind::Never,
                sp(3),
                ConstraintExpr::cmp_var("x", CmpOp::Ge, 8),
                "x >= 8",
            ),
            InvariantClause::new(
                "c3",
                InvariantKind::Keep,
                sp(4),
                ConstraintExpr::BoolVar("locked".into()),
                "locked",
            ),
            InvariantClause::new(
                "c4",
                InvariantKind::Never,
                sp(5),
                ConstraintExpr::BoolVar("locked".into()),
                "locked",
            ),
        ];

        let res = MarcoMusFinder::default().find_muses(&clauses, 16);
        assert!(res.explored_all);
        let mus_set: BTreeSet<Vec<usize>> = res.muses.into_iter().collect();
        let expected: BTreeSet<Vec<usize>> =
            [vec![0, 1], vec![0, 2], vec![3, 4]].into_iter().collect();
        assert_eq!(mus_set, expected);
    }

    #[test]
    fn marco_handles_implication_and_linear_conservation_conflict() {
        let sp = |line| SourceSpan::point("src/escrow.gift", line, 1);
        // always(a + b == 100), always(locked => a >= 60), keep(locked), always(b > 40)
        // Since locked => a >= 60 and b >= 41 => a + b >= 101 != 100 (all 4 needed!).
        let sum_eq_100 = ConstraintExpr::Cmp {
            lhs: LinearExpr::from_terms([("a", 1), ("b", 1)], 0),
            op: CmpOp::Eq,
            rhs: 100,
        };
        let clauses = vec![
            InvariantClause::new(
                "c_sum",
                InvariantKind::Always,
                sp(1),
                sum_eq_100,
                "a + b == 100",
            ),
            InvariantClause::new(
                "c_imp",
                InvariantKind::Always,
                sp(2),
                ConstraintExpr::implies(
                    ConstraintExpr::BoolVar("locked".into()),
                    ConstraintExpr::cmp_var("a", CmpOp::Ge, 60),
                ),
                "locked => a >= 60",
            ),
            InvariantClause::new(
                "c_lock",
                InvariantKind::Keep,
                sp(3),
                ConstraintExpr::BoolVar("locked".into()),
                "locked",
            ),
            InvariantClause::new(
                "c_b",
                InvariantKind::Always,
                sp(4),
                ConstraintExpr::cmp_var("b", CmpOp::Gt, 40),
                "b > 40",
            ),
        ];

        let res = MarcoMusFinder::default().find_muses(&clauses, 10);
        assert_eq!(res.muses, vec![vec![0, 1, 2, 3]]);
    }

    #[test]
    fn marco_returns_empty_muses_when_invariants_are_consistent() {
        let sp = |line| SourceSpan::point("src/ok.gift", line, 1);
        let clauses = vec![
            InvariantClause::new(
                "ok1",
                InvariantKind::Always,
                sp(1),
                ConstraintExpr::cmp_var("balance", CmpOp::Ge, 0),
                "balance >= 0",
            ),
            InvariantClause::new(
                "ok2",
                InvariantKind::Never,
                sp(2),
                ConstraintExpr::cmp_var("balance", CmpOp::Lt, 0),
                "balance < 0",
            ),
        ];

        let res = MarcoMusFinder::default().find_muses(&clauses, 10);
        assert!(res.muses.is_empty());
        assert_eq!(res.msses, vec![vec![0, 1]]);
        assert!(diagnose_invariant_conflicts(&clauses, 10).is_empty());
    }

    #[test]
    fn llm_compact_and_json_formats_are_valid_and_compact() {
        let diag = UnifiedDiagnostic::error(
            DiagDomain::Par,
            "MUT-RECEIVER",
            SourceSpan::new("src/account.gift", 14, 5, 14, 22),
            "mutable receiver `mut self` is forbidden; all methods must be pure values",
        )
        .with_symbol("Account.deposit")
        .with_expected_actual("self", "mut self")
        .with_fix(FixHint::new("return updated Account by value"));

        let compact = render_diagnostics(std::slice::from_ref(&diag), DiagOutputFormat::LlmCompact);
        let json = render_diagnostics(std::slice::from_ref(&diag), DiagOutputFormat::Json);

        assert!(
            compact.starts_with("E-PAR-MUT-RECEIVER@src/account.gift:14:5|sym=Account.deposit|")
        );
        assert!(compact.contains("|exp=self|got=mut self|"));
        assert!(compact.contains("|fix=return updated Account by value"));
        assert!(!compact.contains('\n'));

        assert!(json.contains("\"schema\":\"gift.diag.v1\""));
        assert!(json.contains("\"code\":\"E-PAR-MUT-RECEIVER\""));
        assert!(json.contains("\"domain\":\"E-PAR\""));
        assert!(json.contains("\"error_count\":1"));
        assert!(
            estimate_token_count(&compact) < estimate_token_count(&json),
            "--llm-compact should consume fewer tokens than structured JSON"
        );
    }
}
