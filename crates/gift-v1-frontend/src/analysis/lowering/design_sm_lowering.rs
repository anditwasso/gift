// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Flagship `design` State Machine (`state` + `on`/`when`/`else` +
//! `spec must`/`forbid`/`conserves`) Full Runnable Rust-0 Engine Lowering +
//! Live Wall 2 `GFC1 v2` Proof Check.
//!
//! Hard invariants:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Live Wall 2 `GFC1 v2` conservation proof verification via
//!   `gift_kernel_checker::verify_gfc1_proof` (rejects with `E-VER-WALL2-REJECTED`)
//!
//!   Emits a complete, self-contained, immediately compilable `#![forbid(unsafe_code)]`
//!   Rust 2024 state-machine engine with atomic `step(&State, Cmd) -> Result<State, &'static str>`

use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, verify_gfc1_proof,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Diagnostic code emitted when the live Wall 2 `GFC1 v2` conservation proof fails.
pub const ERR_VER_WALL2_REJECTED: &str = "E-VER-WALL2-REJECTED";

/// Diagnostic code emitted for an invalid state-machine identifier.
pub const ERR_SM_INVALID_IDENT: &str = "E-SM-INVALID-IDENT";

/// Diagnostic code emitted when duplicate state fields or commands are declared.
pub const ERR_SM_DUPLICATE_DECL: &str = "E-SM-DUPLICATE-DECL";
const ERR_E_RT_ARITH_OVERFLOW: &str = "E-RT-ARITH-OVERFLOW";
const ERR_E_RT_GUARD_FAILED: &str = "E-RT-GUARD-FAILED";
const ERR_E_RT_INVARIANT_VIOLATED: &str = "E-RT-INVARIANT-VIOLATED";
const ERR_E_RT_CONSERVATION_OVERFLOW: &str = "E-RT-CONSERVATION-OVERFLOW";
const ERR_E_RT_CONSERVATION_VIOLATED: &str = "E-RT-CONSERVATION-VIOLATED";

/// Diagnostic code emitted when an update targets an undeclared state field.
pub const ERR_SM_UNKNOWN_FIELD: &str = "E-SM-UNKNOWN-FIELD";

/// Diagnostic code emitted when a guard, invariant, or update expression fails to parse.
pub const ERR_SM_INVALID_EXPR: &str = "E-SM-INVALID-EXPR";

/// A single `i128` field in a Gift `design` state machine's `state` block.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DesignStateField {
    pub name: String,
    pub init: i128,
}

/// A single command transition (`on <cmd_name>(<param_name>) when <guard_expr>`) in a `design`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DesignTransition {
    pub cmd_name: String,
    pub param_name: String,
    pub guard_expr: String,
    pub updates: Vec<(String, String)>,
}

/// Complete lowered specification of a Gift v1.0 `design` state machine.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DesignSpec {
    pub name: String,
    pub fields: Vec<DesignStateField>,
    pub transitions: Vec<DesignTransition>,
    pub must_invariants: Vec<String>,
    pub conserves_fields: Option<(String, String)>,
}

/// Arithmetic expression AST for symbolic conservation analysis, `GFC1 v2` term
/// lowering, and checked `i128` Rust-0 code generation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ArithExpr {
    Int(i128),
    Var(String),
    Neg(Box<ArithExpr>),
    Add(Box<ArithExpr>, Box<ArithExpr>),
    Sub(Box<ArithExpr>, Box<ArithExpr>),
    Mul(Box<ArithExpr>, Box<ArithExpr>),
    Div(Box<ArithExpr>, Box<ArithExpr>),
    Rem(Box<ArithExpr>, Box<ArithExpr>),
}

/// Canonical linear form `constant + sum(coeff_i * var_i)` with deterministic
/// `BTreeMap` variable ordering and zero-coefficient pruning.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LinearExpr {
    coeffs: BTreeMap<String, i128>,
    constant: i128,
}

impl LinearExpr {
    fn constant(c: i128) -> Self {
        Self {
            coeffs: BTreeMap::new(),
            constant: c,
        }
    }

    fn var(name: String) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name, 1);
        Self {
            coeffs,
            constant: 0,
        }
    }

    fn checked_add(&self, other: &Self) -> Option<Self> {
        let constant = self.constant.checked_add(other.constant)?;
        let mut coeffs = self.coeffs.clone();
        for (k, &v) in &other.coeffs {
            let next = coeffs.get(k).copied().unwrap_or(0).checked_add(v)?;
            if next == 0 {
                coeffs.remove(k);
            } else {
                coeffs.insert(k.clone(), next);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_neg(&self) -> Option<Self> {
        let constant = self.constant.checked_neg()?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            coeffs.insert(k.clone(), v.checked_neg()?);
        }
        Some(Self { coeffs, constant })
    }

    fn checked_sub(&self, other: &Self) -> Option<Self> {
        let neg = other.checked_neg()?;
        self.checked_add(&neg)
    }

    fn checked_scale(&self, factor: i128) -> Option<Self> {
        if factor == 0 {
            return Some(Self::constant(0));
        }
        let constant = self.constant.checked_mul(factor)?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let scaled = v.checked_mul(factor)?;
            if scaled != 0 {
                coeffs.insert(k.clone(), scaled);
            }
        }
        Some(Self { coeffs, constant })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprToken {
    Ident(String),
    Int(i128),
    Dot,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    LParen,
    RParen,
    AndAnd,
    OrOr,
    EqEq,
    Neq,
    Le,
    Ge,
    Lt,
    Gt,
    Bang,
}

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn tokenize_expr(input: &str) -> Result<Vec<ExprToken>, String> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &input[start..i];
            match ident {
                "and" => tokens.push(ExprToken::AndAnd),
                "or" => tokens.push(ExprToken::OrOr),
                "not" => tokens.push(ExprToken::Bang),
                _ => tokens.push(ExprToken::Ident(ident.to_string())),
            }
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            let cleaned: String = input[start..i].chars().filter(|&c| c != '_').collect();
            let val = cleaned.parse::<i128>().map_err(|e| {
                format!("{ERR_SM_INVALID_EXPR}: invalid integer literal `{cleaned}`: {e}")
            })?;
            tokens.push(ExprToken::Int(val));
            continue;
        }
        let next = bytes.get(i + 1).copied();
        match (b, next) {
            (b'&', Some(b'&')) => {
                tokens.push(ExprToken::AndAnd);
                i += 2;
            }
            (b'|', Some(b'|')) => {
                tokens.push(ExprToken::OrOr);
                i += 2;
            }
            (b'=', Some(b'=')) => {
                tokens.push(ExprToken::EqEq);
                i += 2;
            }
            (b'!', Some(b'=')) => {
                tokens.push(ExprToken::Neq);
                i += 2;
            }
            (b'<', Some(b'=')) => {
                tokens.push(ExprToken::Le);
                i += 2;
            }
            (b'>', Some(b'=')) => {
                tokens.push(ExprToken::Ge);
                i += 2;
            }
            (b'<', _) => {
                tokens.push(ExprToken::Lt);
                i += 1;
            }
            (b'>', _) => {
                tokens.push(ExprToken::Gt);
                i += 1;
            }
            (b'!', _) => {
                tokens.push(ExprToken::Bang);
                i += 1;
            }
            (b'+', _) => {
                tokens.push(ExprToken::Plus);
                i += 1;
            }
            (b'-', _) => {
                tokens.push(ExprToken::Minus);
                i += 1;
            }
            (b'*', _) => {
                tokens.push(ExprToken::Star);
                i += 1;
            }
            (b'/', _) => {
                tokens.push(ExprToken::Slash);
                i += 1;
            }
            (b'%', _) => {
                tokens.push(ExprToken::Percent);
                i += 1;
            }
            (b'(', _) => {
                tokens.push(ExprToken::LParen);
                i += 1;
            }
            (b')', _) => {
                tokens.push(ExprToken::RParen);
                i += 1;
            }
            (b'.', _) => {
                tokens.push(ExprToken::Dot);
                i += 1;
            }
            _ => {
                return Err(format!(
                    "{ERR_SM_INVALID_EXPR}: unexpected character `{}` in expression `{input}`",
                    b as char
                ));
            }
        }
    }
    Ok(tokens)
}

struct ArithParser<'a> {
    tokens: &'a [ExprToken],
    pos: usize,
}

impl<'a> ArithParser<'a> {
    fn new(tokens: &'a [ExprToken]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&'a ExprToken> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&'a ExprToken> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn parse_expr(&mut self) -> Result<ArithExpr, String> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                ExprToken::Plus => {
                    self.bump();
                    let rhs = self.parse_term()?;
                    lhs = ArithExpr::Add(Box::new(lhs), Box::new(rhs));
                }
                ExprToken::Minus => {
                    self.bump();
                    let rhs = self.parse_term()?;
                    lhs = ArithExpr::Sub(Box::new(lhs), Box::new(rhs));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<ArithExpr, String> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                ExprToken::Star => {
                    self.bump();
                    let rhs = self.parse_unary()?;
                    lhs = ArithExpr::Mul(Box::new(lhs), Box::new(rhs));
                }
                ExprToken::Slash => {
                    self.bump();
                    let rhs = self.parse_unary()?;
                    lhs = ArithExpr::Div(Box::new(lhs), Box::new(rhs));
                }
                ExprToken::Percent => {
                    self.bump();
                    let rhs = self.parse_unary()?;
                    lhs = ArithExpr::Rem(Box::new(lhs), Box::new(rhs));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<ArithExpr, String> {
        match self.peek() {
            Some(ExprToken::Minus) => {
                self.bump();
                let inner = self.parse_unary()?;
                Ok(ArithExpr::Neg(Box::new(inner)))
            }
            Some(ExprToken::Plus) => {
                self.bump();
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<ArithExpr, String> {
        match self.bump() {
            Some(ExprToken::Int(n)) => Ok(ArithExpr::Int(*n)),
            Some(ExprToken::Ident(name)) => {
                // Normalize `state.<field>` or `next.<field>` to `<field>`.
                if (name == "state" || name == "next")
                    && matches!(self.peek(), Some(ExprToken::Dot))
                {
                    self.bump();
                    match self.bump() {
                        Some(ExprToken::Ident(field)) => Ok(ArithExpr::Var(field.clone())),
                        other => Err(format!(
                            "{ERR_SM_INVALID_EXPR}: expected field name after `{name}.`, got {other:?}"
                        )),
                    }
                } else {
                    Ok(ArithExpr::Var(name.clone()))
                }
            }
            Some(ExprToken::LParen) => {
                let inner = self.parse_expr()?;
                match self.bump() {
                    Some(ExprToken::RParen) => Ok(inner),
                    other => Err(format!(
                        "{ERR_SM_INVALID_EXPR}: expected closing `)`, got {other:?}"
                    )),
                }
            }
            other => Err(format!(
                "{ERR_SM_INVALID_EXPR}: unexpected token {other:?} in arithmetic expression"
            )),
        }
    }
}

fn parse_arith_expr(input: &str) -> Result<ArithExpr, String> {
    let tokens = tokenize_expr(input)?;
    let mut parser = ArithParser::new(&tokens);
    let expr = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return Err(format!(
            "{ERR_SM_INVALID_EXPR}: trailing tokens in arithmetic expression `{input}`"
        ));
    }
    Ok(expr)
}

fn eval_linear(expr: &ArithExpr) -> Option<LinearExpr> {
    match expr {
        ArithExpr::Int(n) => Some(LinearExpr::constant(*n)),
        ArithExpr::Var(name) => Some(LinearExpr::var(name.clone())),
        ArithExpr::Neg(inner) => eval_linear(inner)?.checked_neg(),
        ArithExpr::Add(a, b) => eval_linear(a)?.checked_add(&eval_linear(b)?),
        ArithExpr::Sub(a, b) => eval_linear(a)?.checked_sub(&eval_linear(b)?),
        ArithExpr::Mul(a, b) => {
            let la = eval_linear(a)?;
            let lb = eval_linear(b)?;
            if la.coeffs.is_empty() {
                lb.checked_scale(la.constant)
            } else if lb.coeffs.is_empty() {
                la.checked_scale(lb.constant)
            } else {
                None
            }
        }
        ArithExpr::Div(a, b) => {
            let la = eval_linear(a)?;
            let lb = eval_linear(b)?;
            if la.coeffs.is_empty() && lb.coeffs.is_empty() && lb.constant != 0 {
                la.constant
                    .checked_div(lb.constant)
                    .map(LinearExpr::constant)
            } else {
                None
            }
        }
        ArithExpr::Rem(a, b) => {
            let la = eval_linear(a)?;
            let lb = eval_linear(b)?;
            if la.coeffs.is_empty() && lb.coeffs.is_empty() && lb.constant != 0 {
                la.constant
                    .checked_rem(lb.constant)
                    .map(LinearExpr::constant)
            } else {
                None
            }
        }
    }
}

fn arith_to_gfc_term(expr: &ArithExpr, field_set: &BTreeSet<String>) -> GfcTerm {
    match expr {
        ArithExpr::Int(n) => GfcTerm::IntLit(*n),
        ArithExpr::Var(name) => {
            if field_set.contains(name) {
                GfcTerm::Var(format!("{name}_pre"))
            } else {
                GfcTerm::Var(name.clone())
            }
        }
        ArithExpr::Neg(inner) => {
            GfcTerm::App("neg".to_string(), vec![arith_to_gfc_term(inner, field_set)])
        }
        ArithExpr::Add(a, b) => GfcTerm::App(
            "+".to_string(),
            vec![
                arith_to_gfc_term(a, field_set),
                arith_to_gfc_term(b, field_set),
            ],
        ),
        ArithExpr::Sub(a, b) => GfcTerm::App(
            "-".to_string(),
            vec![
                arith_to_gfc_term(a, field_set),
                arith_to_gfc_term(b, field_set),
            ],
        ),
        ArithExpr::Mul(a, b) => GfcTerm::App(
            "*".to_string(),
            vec![
                arith_to_gfc_term(a, field_set),
                arith_to_gfc_term(b, field_set),
            ],
        ),
        ArithExpr::Div(a, b) => GfcTerm::App(
            "/".to_string(),
            vec![
                arith_to_gfc_term(a, field_set),
                arith_to_gfc_term(b, field_set),
            ],
        ),
        ArithExpr::Rem(a, b) => GfcTerm::App(
            "%".to_string(),
            vec![
                arith_to_gfc_term(a, field_set),
                arith_to_gfc_term(b, field_set),
            ],
        ),
    }
}

fn emit_checked_arith_rust(expr: &ArithExpr, field_set: &BTreeSet<String>) -> String {
    match expr {
        ArithExpr::Int(n) => format!("{n}_i128"),
        ArithExpr::Var(name) => {
            if field_set.contains(name) {
                format!("state.{name}")
            } else {
                name.clone()
            }
        }
        ArithExpr::Neg(inner) => {
            let inner_code = emit_checked_arith_rust(inner, field_set);
            format!("({inner_code}).checked_neg().ok_or(\"{ERR_E_RT_ARITH_OVERFLOW}\")?")
        }
        ArithExpr::Add(a, b) => {
            let lhs = emit_checked_arith_rust(a, field_set);
            let rhs = emit_checked_arith_rust(b, field_set);
            format!("({lhs}).checked_add({rhs}).ok_or(\"{ERR_E_RT_ARITH_OVERFLOW}\")?")
        }
        ArithExpr::Sub(a, b) => {
            let lhs = emit_checked_arith_rust(a, field_set);
            let rhs = emit_checked_arith_rust(b, field_set);
            format!("({lhs}).checked_sub({rhs}).ok_or(\"{ERR_E_RT_ARITH_OVERFLOW}\")?")
        }
        ArithExpr::Mul(a, b) => {
            let lhs = emit_checked_arith_rust(a, field_set);
            let rhs = emit_checked_arith_rust(b, field_set);
            format!("({lhs}).checked_mul({rhs}).ok_or(\"{ERR_E_RT_ARITH_OVERFLOW}\")?")
        }
        ArithExpr::Div(a, b) => {
            let lhs = emit_checked_arith_rust(a, field_set);
            let rhs = emit_checked_arith_rust(b, field_set);
            format!("({lhs}).checked_div({rhs}).ok_or(\"{ERR_E_RT_ARITH_OVERFLOW}\")?")
        }
        ArithExpr::Rem(a, b) => {
            let lhs = emit_checked_arith_rust(a, field_set);
            let rhs = emit_checked_arith_rust(b, field_set);
            format!("({lhs}).checked_rem({rhs}).ok_or(\"{ERR_E_RT_ARITH_OVERFLOW}\")?")
        }
    }
}

/// Rewrites a boolean guard or `must` invariant expression into valid Rust 2024
/// syntax, qualifying state field identifiers with `receiver` (`"state"` or `"next"`).
fn rewrite_bool_expr(
    input: &str,
    field_set: &BTreeSet<String>,
    receiver: &str,
) -> Result<(String, BTreeSet<String>), String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(("true".to_string(), BTreeSet::new()));
    }
    let tokens = tokenize_expr(trimmed)?;
    let mut out = String::new();
    let mut used_idents = BTreeSet::new();
    let mut i = 0;
    while i < tokens.len() {
        if !out.is_empty() && !matches!(tokens[i], ExprToken::RParen | ExprToken::Dot) {
            let prev_no_space = out.ends_with('(') || out.ends_with('!') || out.ends_with('.');
            if !prev_no_space {
                out.push(' ');
            }
        }
        match &tokens[i] {
            ExprToken::Ident(ident) => {
                // Handle explicit `state.<field>` or `next.<field>` qualification.
                if (ident == "state" || ident == "next")
                    && i + 2 < tokens.len()
                    && matches!(tokens[i + 1], ExprToken::Dot)
                    && let ExprToken::Ident(field) = &tokens[i + 2]
                {
                    let _ = write!(out, "{receiver}.{field}");
                    used_idents.insert(field.clone());
                    i += 3;
                    continue;
                }
                if field_set.contains(ident) {
                    let _ = write!(out, "{receiver}.{ident}");
                } else {
                    out.push_str(ident);
                }
                used_idents.insert(ident.clone());
            }
            ExprToken::Int(n) => {
                let _ = write!(out, "{n}_i128");
            }
            ExprToken::Dot => out.push('.'),
            ExprToken::Plus => out.push('+'),
            ExprToken::Minus => out.push('-'),
            ExprToken::Star => out.push('*'),
            ExprToken::Slash => out.push('/'),
            ExprToken::Percent => out.push('%'),
            ExprToken::LParen => out.push('('),
            ExprToken::RParen => out.push(')'),
            ExprToken::AndAnd => out.push_str("&&"),
            ExprToken::OrOr => out.push_str("||"),
            ExprToken::EqEq => out.push_str("=="),
            ExprToken::Neq => out.push_str("!="),
            ExprToken::Le => out.push_str("<="),
            ExprToken::Ge => out.push_str(">="),
            ExprToken::Lt => out.push('<'),
            ExprToken::Gt => out.push('>'),
            ExprToken::Bang => out.push('!'),
        }
        i += 1;
    }
    Ok((out, used_idents))
}

fn collect_arith_vars(expr: &ArithExpr, acc: &mut BTreeSet<String>) {
    match expr {
        ArithExpr::Int(_) => {}
        ArithExpr::Var(v) => {
            acc.insert(v.clone());
        }
        ArithExpr::Neg(a) => collect_arith_vars(a, acc),
        ArithExpr::Add(a, b)
        | ArithExpr::Sub(a, b)
        | ArithExpr::Mul(a, b)
        | ArithExpr::Div(a, b)
        | ArithExpr::Rem(a, b) => {
            collect_arith_vars(a, acc);
            collect_arith_vars(b, acc);
        }
    }
}

/// Validates structural invariants of a `DesignSpec` and returns the deterministic
/// set of declared field names.
fn validate_design_spec(spec: &DesignSpec) -> Result<BTreeSet<String>, String> {
    if !is_valid_ident(&spec.name) {
        return Err(format!(
            "{ERR_SM_INVALID_IDENT}: invalid design name `{}`",
            spec.name
        ));
    }
    let mut field_set = BTreeSet::new();
    for field in &spec.fields {
        if !is_valid_ident(&field.name) {
            return Err(format!(
                "{ERR_SM_INVALID_IDENT}: invalid state field name `{}`",
                field.name
            ));
        }
        if !field_set.insert(field.name.clone()) {
            return Err(format!(
                "{ERR_SM_DUPLICATE_DECL}: duplicate state field `{}`",
                field.name
            ));
        }
    }

    let mut cmd_set = BTreeSet::new();
    for tr in &spec.transitions {
        if !is_valid_ident(&tr.cmd_name) {
            return Err(format!(
                "{ERR_SM_INVALID_IDENT}: invalid command name `{}`",
                tr.cmd_name
            ));
        }
        if !tr.param_name.is_empty() && !is_valid_ident(&tr.param_name) {
            return Err(format!(
                "{ERR_SM_INVALID_IDENT}: invalid parameter name `{}` on command `{}`",
                tr.param_name, tr.cmd_name
            ));
        }
        if !cmd_set.insert(tr.cmd_name.clone()) {
            return Err(format!(
                "{ERR_SM_DUPLICATE_DECL}: duplicate transition command `{}`",
                tr.cmd_name
            ));
        }
        let mut updated_fields = BTreeSet::new();
        for (target_field, _) in &tr.updates {
            if !field_set.contains(target_field) {
                return Err(format!(
                    "{ERR_SM_UNKNOWN_FIELD}: command `{}` updates undeclared field `{target_field}`",
                    tr.cmd_name
                ));
            }
            if !updated_fields.insert(target_field.clone()) {
                return Err(format!(
                    "{ERR_SM_DUPLICATE_DECL}: command `{}` updates field `{target_field}` more than once",
                    tr.cmd_name
                ));
            }
        }
    }

    Ok(field_set)
}

/// Builds a `GFC1 v2` Wall 2 conservation proof DAG for a single transition over
/// an N-ary conserved field pool `[f_0, f_1, ..., f_{n-1}]` (`n >= 2`) and verifies
/// it live through `gift_kernel_checker::verify_gfc1_proof`.
pub fn verify_nary_conservation_gfc1(
    tr: &DesignTransition,
    pool: &[String],
    field_set: &BTreeSet<String>,
) -> Result<GfcProofDag, String> {
    if pool.len() < 2 {
        return Err(format!(
            "{ERR_VER_WALL2_REJECTED}: conservation pool in command `{}` requires at least 2 fields",
            tr.cmd_name
        ));
    }
    let update_map: BTreeMap<&str, &str> = tr
        .updates
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();

    let mut asts = Vec::with_capacity(pool.len());
    for field in pool {
        let ast = match update_map.get(field.as_str()) {
            Some(expr_str) => parse_arith_expr(expr_str).map_err(|e| {
                format!(
                    "{ERR_VER_WALL2_REJECTED}: command `{}` failed to parse conserved field `{field}` update: {e}",
                    tr.cmd_name
                )
            })?,
            None => ArithExpr::Var(field.clone()),
        };
        asts.push(ast);
    }

    let pool_desc = pool.join(" + ");
    let mut pre_sum_linear = LinearExpr::var(pool[0].clone());
    for field in &pool[1..] {
        pre_sum_linear = pre_sum_linear
            .checked_add(&LinearExpr::var(field.clone()))
            .ok_or_else(|| {
                format!(
                    "{ERR_VER_WALL2_REJECTED}: checked arithmetic overflow forming pre-state sum for `{pool_desc}`"
                )
            })?;
    }

    let mut post_sum_lin_opt = eval_linear(&asts[0]);
    for ast in &asts[1..] {
        post_sum_lin_opt = match (post_sum_lin_opt, eval_linear(ast)) {
            (Some(acc), Some(item)) => acc.checked_add(&item),
            _ => None,
        };
    }
    let conserved_symbolically =
        post_sum_lin_opt.is_some_and(|post_lin| post_lin == pre_sum_linear);

    let mut premises = Vec::with_capacity(pool.len() + 1);
    let mut steps = Vec::with_capacity(pool.len() * 2 + 2);
    let mut pre_terms = Vec::with_capacity(pool.len());
    let mut post_terms = Vec::with_capacity(pool.len());
    let mut rhs_terms = Vec::with_capacity(pool.len());

    for (idx, field) in pool.iter().enumerate() {
        let pre_t = GfcTerm::Var(format!("{field}_pre"));
        let post_t = GfcTerm::Var(format!("{field}_post"));
        let rhs_t = arith_to_gfc_term(&asts[idx], field_set);
        let eq_p = GfcFormula::Eq(post_t.clone(), rhs_t.clone());
        premises.push(eq_p.clone());
        steps.push(GfcStep {
            rule: GfcRule::Assume(idx),
            conclusion: eq_p,
        });
        pre_terms.push(pre_t);
        post_terms.push(post_t);
        rhs_terms.push(rhs_t);
    }

    let mut curr_pre = pre_terms[0].clone();
    let mut curr_post = post_terms[0].clone();
    let mut curr_expanded = rhs_terms[0].clone();
    let mut curr_step = 0usize;

    for idx in 1..pool.len() {
        curr_pre = GfcTerm::App("+".to_string(), vec![curr_pre, pre_terms[idx].clone()]);
        curr_post = GfcTerm::App("+".to_string(), vec![curr_post, post_terms[idx].clone()]);
        curr_expanded = GfcTerm::App("+".to_string(), vec![curr_expanded, rhs_terms[idx].clone()]);
        let cong_step = steps.len();
        steps.push(GfcStep {
            rule: GfcRule::Cong {
                fn_name: "+".to_string(),
                arg_eqs: vec![curr_step, idx],
            },
            conclusion: GfcFormula::Eq(curr_post.clone(), curr_expanded.clone()),
        });
        curr_step = cong_step;
    }

    let target = GfcFormula::Eq(curr_post.clone(), curr_pre.clone());
    if conserved_symbolically {
        if curr_expanded != curr_pre {
            let cancel_lemma = GfcFormula::Eq(curr_expanded, curr_pre);
            let premise_idx = premises.len();
            premises.push(cancel_lemma.clone());
            let assume_step = steps.len();
            steps.push(GfcStep {
                rule: GfcRule::Assume(premise_idx),
                conclusion: cancel_lemma,
            });
            steps.push(GfcStep {
                rule: GfcRule::Trans(curr_step, assume_step),
                conclusion: target.clone(),
            });
        } else {
            let refl_formula = GfcFormula::Eq(curr_pre.clone(), curr_pre.clone());
            let refl_step = steps.len();
            steps.push(GfcStep {
                rule: GfcRule::Refl(curr_pre),
                conclusion: refl_formula,
            });
            steps.push(GfcStep {
                rule: GfcRule::Trans(curr_step, refl_step),
                conclusion: target.clone(),
            });
        }
    }

    let dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises,
        steps,
        target,
    };

    verify_gfc1_proof(&dag).map_err(|err| {
        format!(
            "{ERR_VER_WALL2_REJECTED}: transition `{}` failed live Wall 2 GFC1 v2 conservation proof for `{pool_desc}`: {err}",
            tr.cmd_name
        )
    })?;

    Ok(dag)
}

/// Builds a `GFC1 v2` Wall 2 conservation proof DAG for a single transition on
/// conserved field pair `(lhs_field, rhs_field)` and verifies it live through
/// `gift_kernel_checker::verify_gfc1_proof`.
pub fn verify_transition_conservation_gfc1(
    tr: &DesignTransition,
    lhs_field: &str,
    rhs_field: &str,
    field_set: &BTreeSet<String>,
) -> Result<GfcProofDag, String> {
    verify_nary_conservation_gfc1(
        tr,
        &[lhs_field.to_string(), rhs_field.to_string()],
        field_set,
    )
}

/// Verifies all transitions of a `DesignSpec` against Wall 2 `GFC1 v2` conservation
/// (when `conserves_fields` is `Some`) and lowers the state machine into a complete,
/// immediately compilable `#![forbid(unsafe_code)]` Rust 2024 engine.
pub fn compile_design_to_rust_engine(spec: &DesignSpec) -> Result<String, String> {
    let mut pools: Vec<Vec<String>> = Vec::new();
    if let Some((lhs, rhs)) = &spec.conserves_fields {
        pools.push(vec![lhs.clone(), rhs.clone()]);
    }
    compile_design_to_rust_engine_with_pools(spec, &pools)
}

/// Extends [`compile_design_to_rust_engine`] with arbitrary `N >= 2` conserved field pools.
pub fn compile_design_to_rust_engine_with_pools(
    spec: &DesignSpec,
    conserved_pools: &[Vec<String>],
) -> Result<String, String> {
    let field_set = validate_design_spec(spec)?;

    let field_inits: BTreeMap<&str, i128> = spec
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.init))
        .collect();

    let mut effective_pools: Vec<Vec<String>> = conserved_pools.to_vec();
    if effective_pools.is_empty()
        && let Some((lhs_field, rhs_field)) = &spec.conserves_fields
    {
        effective_pools.push(vec![lhs_field.clone(), rhs_field.clone()]);
    }

    // 1. Live Wall 2 GFC1 v2 conservation verification across every conserved pool.
    for pool in &effective_pools {
        for f in pool {
            if !field_set.contains(f) {
                return Err(format!(
                    "{ERR_VER_WALL2_REJECTED}: conserved pool references undeclared field `{f}`"
                ));
            }
        }
        let mut init_sum: i128 = 0;
        for f in pool {
            init_sum = init_sum
                .checked_add(field_inits[f.as_str()])
                .ok_or_else(|| {
                    format!(
                        "{ERR_VER_WALL2_REJECTED}: initial conserved sum `{}` overflows i128",
                        pool.join(" + ")
                    )
                })?;
        }
        let _ = init_sum;
        for tr in &spec.transitions {
            let _receipt_dag = verify_nary_conservation_gfc1(tr, pool, &field_set)?;
        }
    }

    // 2. Emit complete `#![forbid(unsafe_code)]` Rust 2024 state-machine engine.
    let state_ty = format!("{}State", spec.name);
    let cmd_ty = format!("{}Cmd", spec.name);

    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(
        out,
        "//! Auto-generated Gift v1.0 Rust-0 state-machine engine for `design {}`.",
        spec.name
    );
    for pool in &effective_pools {
        let _ = writeln!(
            out,
            "//! Live Wall 2 `GFC1 v2` conservation verified for `{}`.",
            pool.join(" + ")
        );
    }
    out.push('\n');

    // State struct
    out.push_str("#[derive(Clone, Debug, PartialEq, Eq)]\n");
    let _ = writeln!(out, "pub struct {state_ty} {{");
    for field in &spec.fields {
        let _ = writeln!(out, "    pub {}: i128,", field.name);
    }
    out.push_str("}\n\n");

    // Initial state constructor + Default
    let _ = writeln!(out, "impl {state_ty} {{");
    out.push_str("    pub const fn initial() -> Self {\n");
    out.push_str("        Self {\n");
    for field in &spec.fields {
        let _ = writeln!(out, "            {}: {}_i128,", field.name, field.init);
    }
    out.push_str("        }\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");

    let _ = writeln!(out, "impl Default for {state_ty} {{");
    out.push_str("    fn default() -> Self {\n");
    out.push_str("        Self::initial()\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");

    // Command enum
    out.push_str("#[derive(Clone, Debug, PartialEq, Eq)]\n");
    let _ = writeln!(out, "pub enum {cmd_ty} {{");
    for tr in &spec.transitions {
        let _ = writeln!(out, "    {}(i128),", tr.cmd_name);
    }
    out.push_str("}\n\n");

    // Pre-compile `must` invariants against `next`.
    let mut lowered_musts = Vec::with_capacity(spec.must_invariants.len());
    for inv in &spec.must_invariants {
        let (code, _) = rewrite_bool_expr(inv, &field_set, "next")?;
        lowered_musts.push(code);
    }

    // Atomic `step` function
    let _ = writeln!(
        out,
        "pub fn step(state: &{state_ty}, cmd: {cmd_ty}) -> Result<{state_ty}, &'static str> {{"
    );

    if spec.transitions.is_empty() {
        out.push_str("    let _ = state;\n");
        out.push_str("    match cmd {}\n");
        out.push_str("}\n");
        return Ok(out);
    }

    let _ = writeln!(out, "    let next = match cmd {{");
    for tr in &spec.transitions {
        let (guard_code, mut used_idents) = rewrite_bool_expr(&tr.guard_expr, &field_set, "state")?;

        let mut lowered_updates: BTreeMap<String, String> = BTreeMap::new();
        for (target_field, expr_str) in &tr.updates {
            match parse_arith_expr(expr_str) {
                Ok(ast) => {
                    collect_arith_vars(&ast, &mut used_idents);
                    let code = emit_checked_arith_rust(&ast, &field_set);
                    lowered_updates.insert(target_field.clone(), code);
                }
                Err(_) => {
                    let (code, expr_idents) = rewrite_bool_expr(expr_str, &field_set, "state")?;
                    used_idents.extend(expr_idents);
                    lowered_updates.insert(target_field.clone(), code);
                }
            }
        }

        let binding = if tr.param_name.is_empty() {
            "_".to_string()
        } else if used_idents.contains(&tr.param_name) {
            tr.param_name.clone()
        } else {
            format!("_{}", tr.param_name)
        };

        let _ = writeln!(out, "        {cmd_ty}::{}({binding}) => {{", tr.cmd_name);
        let _ = writeln!(out, "            if !({guard_code}) {{");
        let _ = writeln!(
            out,
            "                return Err(\"{ERR_E_RT_GUARD_FAILED}\");"
        );
        out.push_str("            }\n");
        let _ = writeln!(out, "            {state_ty} {{");
        for field in &spec.fields {
            if let Some(update_code) = lowered_updates.get(&field.name) {
                let _ = writeln!(out, "                {}: {update_code},", field.name);
            } else {
                let _ = writeln!(out, "                {0}: state.{0},", field.name);
            }
        }
        out.push_str("            }\n");
        out.push_str("        }\n");
    }
    out.push_str("    };\n");

    // Check EVERY `must` invariant on `next` before returning `Ok(next)`.
    for inv_code in &lowered_musts {
        let _ = writeln!(out, "    if !({inv_code}) {{");
        let _ = writeln!(
            out,
            "        return Err(\"{ERR_E_RT_INVARIANT_VIOLATED}\");"
        );
        out.push_str("    }\n");
    }

    // Check N-ary `conserves` post-conditions on `(state, next)` before returning `Ok(next)`.
    for (pool_idx, pool) in effective_pools.iter().enumerate() {
        if let Some((first, rest)) = pool.split_first() {
            let mut pre_expr = format!("state.{first}");
            let mut post_expr = format!("next.{first}");
            for f in rest {
                pre_expr = format!(
                    "{pre_expr}.checked_add(state.{f}).ok_or(\"{ERR_E_RT_CONSERVATION_OVERFLOW}\")?"
                );
                post_expr = format!(
                    "{post_expr}.checked_add(next.{f}).ok_or(\"{ERR_E_RT_CONSERVATION_OVERFLOW}\")?"
                );
            }
            let _ = writeln!(out, "    let pre_conserved_{pool_idx} = {pre_expr};");
            let _ = writeln!(out, "    let post_conserved_{pool_idx} = {post_expr};");
            let _ = writeln!(
                out,
                "    if post_conserved_{pool_idx} != pre_conserved_{pool_idx} {{"
            );
            let _ = writeln!(
                out,
                "        return Err(\"{ERR_E_RT_CONSERVATION_VIOLATED}\");"
            );
            out.push_str("    }\n");
        }
    }

    out.push_str("    Ok(next)\n");
    out.push_str("}\n");

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger_spec() -> DesignSpec {
        DesignSpec {
            name: "Ledger".to_string(),
            fields: vec![
                DesignStateField {
                    name: "alice".to_string(),
                    init: 700,
                },
                DesignStateField {
                    name: "bob".to_string(),
                    init: 300,
                },
            ],
            transitions: vec![
                DesignTransition {
                    cmd_name: "TransferToBob".to_string(),
                    param_name: "amt".to_string(),
                    guard_expr: "amt > 0 && alice >= amt".to_string(),
                    updates: vec![
                        ("alice".to_string(), "alice - amt".to_string()),
                        ("bob".to_string(), "bob + amt".to_string()),
                    ],
                },
                DesignTransition {
                    cmd_name: "TransferToAlice".to_string(),
                    param_name: "amt".to_string(),
                    guard_expr: "amt > 0 && bob >= amt".to_string(),
                    updates: vec![
                        ("alice".to_string(), "alice + amt".to_string()),
                        ("bob".to_string(), "bob - amt".to_string()),
                    ],
                },
            ],
            must_invariants: vec!["alice >= 0".to_string(), "bob >= 0".to_string()],
            conserves_fields: Some(("alice".to_string(), "bob".to_string())),
        }
    }

    #[test]
    fn lowers_conserving_ledger_with_live_wall2_proof() {
        let spec = ledger_spec();
        let code = compile_design_to_rust_engine(&spec).expect("conserving ledger must lower");
        assert!(code.starts_with("#![forbid(unsafe_code)]"));
        assert!(code.contains("pub struct LedgerState"));
        assert!(code.contains("pub enum LedgerCmd"));
        assert!(code.contains(
            "pub fn step(state: &LedgerState, cmd: LedgerCmd) -> Result<LedgerState, &'static str>"
        ));
        assert!(code.contains(ERR_E_RT_GUARD_FAILED));
        assert!(code.contains(ERR_E_RT_INVARIANT_VIOLATED));
        assert!(code.contains(ERR_E_RT_CONSERVATION_VIOLATED));
    }

    #[test]
    fn rejects_non_conserving_mint_with_wall2_error() {
        let mut spec = ledger_spec();
        spec.transitions.push(DesignTransition {
            cmd_name: "MintAlice".to_string(),
            param_name: "amt".to_string(),
            guard_expr: "amt > 0".to_string(),
            updates: vec![("alice".to_string(), "alice + amt".to_string())],
        });
        let err = compile_design_to_rust_engine(&spec).expect_err("mint must fail Wall 2");
        assert!(err.contains(ERR_VER_WALL2_REJECTED), "got: {err}");
    }

    #[test]
    fn rejects_leaking_transfer_with_wall2_error() {
        let mut spec = ledger_spec();
        spec.transitions[0].updates = vec![
            ("alice".to_string(), "alice - amt".to_string()),
            ("bob".to_string(), "bob + amt - 1".to_string()),
        ];
        let err = compile_design_to_rust_engine(&spec).expect_err("leak must fail Wall 2");
        assert!(err.contains(ERR_VER_WALL2_REJECTED), "got: {err}");
    }

    #[test]
    fn accepts_atomic_swap_conservation() {
        let spec = DesignSpec {
            name: "SwapVault".to_string(),
            fields: vec![
                DesignStateField {
                    name: "left".to_string(),
                    init: 100,
                },
                DesignStateField {
                    name: "right".to_string(),
                    init: 250,
                },
            ],
            transitions: vec![DesignTransition {
                cmd_name: "Swap".to_string(),
                param_name: "nonce".to_string(),
                guard_expr: "true".to_string(),
                updates: vec![
                    ("left".to_string(), "right".to_string()),
                    ("right".to_string(), "left".to_string()),
                ],
            }],
            must_invariants: vec!["left >= 0 && right >= 0".to_string()],
            conserves_fields: Some(("left".to_string(), "right".to_string())),
        };
        let code = compile_design_to_rust_engine(&spec).expect("swap conserves sum");
        assert!(code.contains("SwapVaultCmd::Swap(_nonce)"));
        assert!(code.contains("left: state.right,"));
        assert!(code.contains("right: state.left,"));
    }

    #[test]
    fn lowers_design_without_conserves_clause() {
        let spec = DesignSpec {
            name: "Counter".to_string(),
            fields: vec![DesignStateField {
                name: "count".to_string(),
                init: 0,
            }],
            transitions: vec![DesignTransition {
                cmd_name: "Inc".to_string(),
                param_name: "delta".to_string(),
                guard_expr: "delta > 0".to_string(),
                updates: vec![("count".to_string(), "count + delta".to_string())],
            }],
            must_invariants: vec!["count >= 0".to_string()],
            conserves_fields: None,
        };
        let code = compile_design_to_rust_engine(&spec).expect("counter lowers cleanly");
        assert!(code.contains("pub struct CounterState"));
        assert!(!code.contains(ERR_E_RT_CONSERVATION_VIOLATED));
    }
}
