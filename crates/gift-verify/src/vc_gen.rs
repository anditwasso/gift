// SPDX-License-Identifier: MPL-2.0
//! Real `UpqModule` contract-to-VC compiler, dual-witness anti-tautology checker,
//! and AARA binomial potential verification pipeline (RFC-002 Pillar 1).
//!
//! Compiles `always`, `keep`, and `never` contracts from [`UpqModule`] into
//! non-tautological SMT-LIB2 / GFC3 verification obligations, enforces both
//! premise-satisfiability (`w_sat`) and violation-reachability (`w_viol`) witnesses,
//! and binds exact AARA cost bounds via [`verify_aara_binomial_cost_bound`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read as _, Write as _};
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

use gift_ir::hash::{HashDomain, domain_hash_fields};
use gift_ir::module::{CmpPred, UpqModule};
use gift_ir::upq::{OpCode, OperandEnc};

use crate::gfc3_emit::{
    DagTerm, Gfc3Emitter, ProofStep, TermSort, WitnessAssign, WitnessValue, encode_lit,
    i256_from_i64,
};
use crate::portfolio::{PortfolioConfig, SolverPortfolio};
use crate::smtlib::{
    AaraBinomialPotential, AaraCostCertificate, AaraCostConstraint, BuiltinDecisionEngine,
    CheckSatResult, EvalValue, Model, ProofTrace, SmtLogic, SmtScript, Sort, Term,
    verify_aara_binomial_cost_bound,
};
use crate::{UnknownReason, VerifyBudget};

/// Normalized contract kind extracted from [`UpqModule::contracts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContractKind {
    Always,
    Keep,
    Never,
}

impl ContractKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "always" => Some(Self::Always),
            "keep" => Some(Self::Keep),
            "never" => Some(Self::Never),
            _ => None,
        }
    }

    /// Canonical keyword string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Keep => "keep",
            Self::Never => "never",
        }
    }
}

/// Failure returned by VC compilation, dual-witness anti-tautology, or AARA checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VcGenError {
    UnsupportedContractKind {
        label: String,
        kind: String,
    },
    EmptyExpression {
        label: String,
    },
    ParseError {
        label: String,
        expr_src: String,
        detail: String,
    },
    VacuousPremises {
        label: String,
        detail: String,
    },
    TautologicalGoal {
        label: String,
        expr_src: String,
    },
    AaraCostViolation {
        detail: String,
    },
    BudgetExhausted {
        detail: String,
    },
    EmitFailed {
        detail: String,
    },
}

impl fmt::Display for VcGenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedContractKind { label, kind } => {
                write!(f, "contract `{label}` has unsupported kind `{kind}`")
            }
            Self::EmptyExpression { label } => {
                write!(f, "contract `{label}` has an empty expression")
            }
            Self::ParseError {
                label,
                expr_src,
                detail,
            } => write!(
                f,
                "contract `{label}` (`{expr_src}`) failed to parse: {detail}"
            ),
            Self::VacuousPremises { label, detail } => {
                write!(
                    f,
                    "contract `{label}` has vacuous/unsatisfiable premises: {detail}"
                )
            }
            Self::TautologicalGoal { label, expr_src } => write!(
                f,
                "contract `{label}` (`{expr_src}`) is a trivial tautology (no violation witness w_viol)"
            ),
            Self::AaraCostViolation { detail } => {
                write!(f, "AARA binomial potential verification failed: {detail}")
            }
            Self::BudgetExhausted { detail } => {
                write!(f, "verification budget exhausted: {detail}")
            }
            Self::EmitFailed { detail } => {
                write!(f, "GFC3 certificate emission failed: {detail}")
            }
        }
    }
}

/// A single compiled, non-tautological verification obligation derived from `UpqModule`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VcObligation {
    pub contract_id: u32,
    pub kind: ContractKind,
    pub label: String,
    pub expr_src: String,
    pub var_sorts: BTreeMap<String, Sort>,
    pub premises: Vec<Term>,
    pub goal: Term,
    pub smt_script: SmtScript,
}

/// Dual-witness anti-tautology certificate (RFC-002 §2.1):
/// - `w_sat` proves premise satisfiability (`SAT(P)`), blocking ex falso vacuity.
/// - `w_viol` proves violation reachability (`SAT(!G)`), blocking trivial tautologies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DualWitnessCertificate {
    pub contract_id: u32,
    pub label: String,
    pub w_sat: Model,
    pub w_viol: Model,
}

/// Compiled module-wide verification obligations and AARA cost constraints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledModuleVc {
    pub module_name: String,
    pub premises: Vec<Term>,
    pub obligations: Vec<VcObligation>,
    pub var_sorts: BTreeMap<String, Sort>,
    pub aara_constraints: Vec<AaraCostConstraint>,
}

/// End-to-end verification report combining compiled VCs, dual witnesses, AARA potential,
/// and the emitted `GFC3-v1` proof certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleVcReport {
    pub module_name: String,
    pub obligations_compiled: usize,
    pub dual_witnesses: Vec<DualWitnessCertificate>,
    pub aara_certificate: AaraCostCertificate,
    pub gfc3_bytes: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Recursive-descent Gift contract expression parser -> smtlib::Term
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Int(i64),
    Bool(bool),
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Bang,
    EqEq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Implies,
}

fn tokenize_contract_expr(src: &str) -> Result<Vec<Tok>, String> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < bytes.len() {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let next = bytes.get(i + 1).copied();
        if b == b'=' && next == Some(b'=') && bytes.get(i + 2).copied() == Some(b'>') {
            out.push(Tok::Implies);
            i += 3;
            continue;
        }
        match (b, next) {
            (b'=', Some(b'=')) => {
                out.push(Tok::EqEq);
                i += 2;
            }
            (b'!', Some(b'=')) => {
                out.push(Tok::Neq);
                i += 2;
            }
            (b'<', Some(b'=')) => {
                out.push(Tok::Le);
                i += 2;
            }
            (b'>', Some(b'=')) => {
                out.push(Tok::Ge);
                i += 2;
            }
            (b'&', Some(b'&')) => {
                out.push(Tok::AndAnd);
                i += 2;
            }
            (b'|', Some(b'|')) => {
                out.push(Tok::OrOr);
                i += 2;
            }
            (b'=', Some(b'>')) | (b'-', Some(b'>')) => {
                out.push(Tok::Implies);
                i += 2;
            }
            (b'(', _) => {
                out.push(Tok::LParen);
                i += 1;
            }
            (b')', _) => {
                out.push(Tok::RParen);
                i += 1;
            }
            (b'+', _) => {
                out.push(Tok::Plus);
                i += 1;
            }
            (b'-', _) => {
                out.push(Tok::Minus);
                i += 1;
            }
            (b'*', _) => {
                out.push(Tok::Star);
                i += 1;
            }
            (b'!', _) => {
                out.push(Tok::Bang);
                i += 1;
            }
            (b'<', _) => {
                out.push(Tok::Lt);
                i += 1;
            }
            (b'>', _) => {
                out.push(Tok::Gt);
                i += 1;
            }
            (c, _) if c.is_ascii_digit() => {
                let start = i;
                while bytes
                    .get(i)
                    .is_some_and(|ch| ch.is_ascii_digit() || *ch == b'_')
                {
                    i += 1;
                }
                let raw: String = src
                    .get(start..i)
                    .unwrap_or("")
                    .chars()
                    .filter(|&ch| ch != '_')
                    .collect();
                let val = raw
                    .parse::<i64>()
                    .map_err(|_| format!("integer literal out of i64 range: `{raw}`"))?;
                out.push(Tok::Int(val));
            }
            (c, _) if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while bytes
                    .get(i)
                    .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == b'_' || *ch == b'.')
                {
                    i += 1;
                }
                let ident = src.get(start..i).unwrap_or("");
                match ident {
                    "true" => out.push(Tok::Bool(true)),
                    "false" => out.push(Tok::Bool(false)),
                    "and" => out.push(Tok::AndAnd),
                    "or" => out.push(Tok::OrOr),
                    "not" => out.push(Tok::Bang),
                    _ => out.push(Tok::Ident(ident.replace('.', "__"))),
                }
            }
            (other, _) => {
                return Err(format!(
                    "unexpected character `{}` at byte offset {i}",
                    other as char
                ));
            }
        }
    }
    Ok(out)
}

struct ExprParser<'a> {
    toks: &'a [Tok],
    pos: usize,
}

impl<'a> ExprParser<'a> {
    fn new(toks: &'a [Tok]) -> Self {
        Self { toks, pos: 0 }
    }

    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos)
    }

    fn bump(&mut self) -> Option<&'a Tok> {
        let tok = self.toks.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn parse_implies(&mut self) -> Result<Term, String> {
        let lhs = self.parse_or()?;
        if matches!(self.peek(), Some(Tok::Implies)) {
            self.bump();
            let rhs = self.parse_implies()?;
            return Ok(Term::implies(lhs, rhs));
        }
        Ok(lhs)
    }

    fn parse_or(&mut self) -> Result<Term, String> {
        let mut items = vec![self.parse_and()?];
        while matches!(self.peek(), Some(Tok::OrOr)) {
            self.bump();
            items.push(self.parse_and()?);
        }
        if items.len() == 1 {
            Ok(items.remove(0))
        } else {
            Ok(Term::or(items))
        }
    }

    fn parse_and(&mut self) -> Result<Term, String> {
        let mut items = vec![self.parse_cmp()?];
        while matches!(self.peek(), Some(Tok::AndAnd)) {
            self.bump();
            items.push(self.parse_cmp()?);
        }
        if items.len() == 1 {
            Ok(items.remove(0))
        } else {
            Ok(Term::and(items))
        }
    }

    fn parse_cmp(&mut self) -> Result<Term, String> {
        let lhs = self.parse_add()?;
        let op = match self.peek() {
            Some(Tok::EqEq | Tok::Neq | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge) => self.bump(),
            _ => return Ok(lhs),
        };
        let rhs = self.parse_add()?;
        Ok(match op {
            Some(Tok::EqEq) => Term::eq(lhs, rhs),
            Some(Tok::Neq) => Term::neq(lhs, rhs),
            Some(Tok::Lt) => Term::lt(lhs, rhs),
            Some(Tok::Le) => Term::le(lhs, rhs),
            Some(Tok::Gt) => Term::gt(lhs, rhs),
            Some(Tok::Ge) => Term::ge(lhs, rhs),
            _ => lhs,
        })
    }

    fn parse_add(&mut self) -> Result<Term, String> {
        let mut acc = self.parse_mul()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.bump();
                    let rhs = self.parse_mul()?;
                    acc = Term::add(vec![acc, rhs]);
                }
                Some(Tok::Minus) => {
                    self.bump();
                    let rhs = self.parse_mul()?;
                    acc = Term::sub(acc, rhs);
                }
                _ => break,
            }
        }
        Ok(acc)
    }

    fn parse_mul(&mut self) -> Result<Term, String> {
        let mut acc = self.parse_unary()?;
        while matches!(self.peek(), Some(Tok::Star)) {
            self.bump();
            let rhs = self.parse_unary()?;
            acc = Term::mul(acc, rhs);
        }
        Ok(acc)
    }

    fn parse_unary(&mut self) -> Result<Term, String> {
        match self.peek() {
            Some(Tok::Bang) => {
                self.bump();
                Ok(Term::not(self.parse_unary()?))
            }
            Some(Tok::Minus) => {
                self.bump();
                let inner = self.parse_unary()?;
                match inner {
                    Term::ConstInt(v) => v
                        .checked_neg()
                        .map(Term::ConstInt)
                        .ok_or_else(|| String::from("integer negation overflow")),
                    other => Ok(Term::sub(Term::int_val(0), other)),
                }
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<Term, String> {
        match self.bump() {
            Some(Tok::Int(v)) => Ok(Term::int_val(*v)),
            Some(Tok::Bool(b)) => Ok(Term::bool_val(*b)),
            Some(Tok::Ident(name)) => Ok(Term::var(name.clone())),
            Some(Tok::LParen) => {
                let inner = self.parse_implies()?;
                if !matches!(self.bump(), Some(Tok::RParen)) {
                    return Err(String::from("expected closing `)`"));
                }
                Ok(inner)
            }
            Some(other) => Err(format!("unexpected token `{other:?}`")),
            None => Err(String::from("unexpected end of contract expression")),
        }
    }
}

/// Parses a Gift contract expression string into a typed [`crate::smtlib::Term`].
///
/// Supports binary comparisons (`<=`, `>=`, `<`, `>`, `==`, `!=`), integer arithmetic
/// (`+`, `-`, `*`, unary `-`), logical connectives (`&&`, `||`, `!`, `==>`, `=>`, `->`),
/// parentheses, and dotted field paths lowered hygienically into SMT identifiers.
///
/// # Errors
/// Returns `Err` if `expr_src` is empty, contains invalid characters or out-of-range
/// `i64` literals, has mismatched parentheses or unexpected tokens, overflows unary
/// negation, or leaves unconsumed trailing tokens.
pub fn parse_contract_expr(expr_src: &str) -> Result<Term, String> {
    let trimmed = expr_src.trim();
    if trimmed.is_empty() {
        return Err(String::from("empty expression"));
    }
    let toks = tokenize_contract_expr(trimmed)?;
    if toks.is_empty() {
        return Err(String::from("no tokens in expression"));
    }
    let mut parser = ExprParser::new(&toks);
    let term = parser.parse_implies()?;
    if parser.pos != toks.len() {
        return Err(format!(
            "unexpected trailing token `{:?}`",
            toks.get(parser.pos)
        ));
    }
    Ok(term)
}

fn is_bool_term(term: &Term) -> bool {
    matches!(
        term,
        Term::ConstBool(_)
            | Term::Not(_)
            | Term::And(_)
            | Term::Or(_)
            | Term::Implies(_, _)
            | Term::Eq(_, _)
            | Term::Lt(_, _)
            | Term::Le(_, _)
    )
}

/// Collects variable identifiers and inferred SMT sorts from a parsed contract `Term`.
pub fn collect_var_sorts(term: &Term, expect_bool: bool, out: &mut BTreeMap<String, Sort>) {
    match term {
        Term::ConstBool(_) | Term::ConstInt(_) => {}
        Term::Var(name) => {
            let inferred = if expect_bool { Sort::Bool } else { Sort::Int };
            out.entry(name.clone())
                .and_modify(|existing| {
                    if *existing == Sort::Bool && inferred == Sort::Int {
                        *existing = Sort::Int;
                    }
                })
                .or_insert(inferred);
        }
        Term::Not(inner) => collect_var_sorts(inner, true, out),
        Term::And(items) | Term::Or(items) => {
            for item in items {
                collect_var_sorts(item, true, out);
            }
        }
        Term::Implies(lhs, rhs) => {
            collect_var_sorts(lhs, true, out);
            collect_var_sorts(rhs, true, out);
        }
        Term::Eq(lhs, rhs) => {
            let is_bool_eq = is_bool_term(lhs) || is_bool_term(rhs);
            collect_var_sorts(lhs, is_bool_eq, out);
            collect_var_sorts(rhs, is_bool_eq, out);
        }
        Term::Lt(lhs, rhs) | Term::Le(lhs, rhs) | Term::Sub(lhs, rhs) | Term::Mul(lhs, rhs) => {
            collect_var_sorts(lhs, false, out);
            collect_var_sorts(rhs, false, out);
        }
        Term::Add(items) => {
            for item in items {
                collect_var_sorts(item, false, out);
            }
        }
        Term::Ite(c, t, e) => {
            collect_var_sorts(c, true, out);
            collect_var_sorts(t, expect_bool, out);
            collect_var_sorts(e, expect_bool, out);
        }
        Term::Select(arr, idx) => {
            collect_var_sorts(arr, false, out);
            collect_var_sorts(idx, false, out);
        }
        Term::Store(arr, idx, val) => {
            collect_var_sorts(arr, false, out);
            collect_var_sorts(idx, false, out);
            collect_var_sorts(val, false, out);
        }
    }
}

fn extract_aara_constraints(module: &UpqModule) -> Vec<AaraCostConstraint> {
    if module.functions.is_empty() {
        return vec![AaraCostConstraint::base(
            format!("{}::module_entry", module.name),
            0,
        )];
    }
    let mut constraints = Vec::with_capacity(module.functions.len());
    for (idx, arena) in module.functions.iter().enumerate() {
        let fn_name = module
            .find_sig_by_id(arena.fn_def_id)
            .map_or_else(|| format!("fn_{idx}"), |s| s.name.clone());
        let label = format!("{}::{fn_name}", module.name);
        let step_cost = (arena.nodes.len().max(1)) as i128;
        let has_loop = arena
            .block_spans
            .iter()
            .any(|b| (b.loop_depth_and_flags & 0xFFFF) > 0);
        if has_loop {
            constraints.push(AaraCostConstraint::step(label, 1, 1, step_cost));
        } else {
            constraints.push(AaraCostConstraint::base(label, step_cost));
        }
    }
    constraints
}

fn negate_term_nnf(term: &Term) -> Term {
    match term {
        Term::ConstBool(b) => Term::bool_val(!b),
        Term::Not(inner) => (**inner).clone(),
        Term::Lt(a, b) => Term::le((**b).clone(), (**a).clone()),
        Term::Le(a, b) => Term::lt((**b).clone(), (**a).clone()),
        Term::And(items) => Term::or(items.iter().map(negate_term_nnf).collect()),
        Term::Or(items) => Term::and(items.iter().map(negate_term_nnf).collect()),
        Term::Implies(a, b) => Term::and(vec![(**a).clone(), negate_term_nnf(b)]),
        other => Term::not(other.clone()),
    }
}

/// Deterministically summarizes pure scalar, arithmetic, comparison, select, and ADT
/// (`ConstInt`, `ConstBool`, `ConstUnit`, `ZeroInit`, `IAdd`, `ISub`, `IMul`, `INeg`,
/// `IDivS`/`IDivU`, `IRemS`/`IRemU`, `ICmp`, `Select`/`CtSelect`, `StructNew`/`StructProj`,
/// `TupleNew`/`TupleProj`, `EnumNew`/`EnumTag`/`EnumPayload`) SSA dataflow facts for
/// `module.functions[fn_idx]` using ordered `BTreeMap` resolution, with explicit 101/101
/// `OpCode` coverage and zero opaque `_ =>` wildcards.
///
/// Returns an empty `Vec` if `fn_idx` is out of bounds.
#[must_use]
pub fn extract_fn_ir_summary(module: &UpqModule, fn_idx: usize) -> Vec<String> {
    let Some(arena) = module.functions.get(fn_idx) else {
        return Vec::new();
    };
    let mut node_names: BTreeMap<u32, String> = BTreeMap::new();
    for (idx, &node) in arena.nodes.iter().enumerate() {
        let nid = idx as u32;
        let name = if node.opcode() == Some(OpCode::Param) {
            module
                .param_name(arena.fn_def_id, node.a as usize)
                .map_or_else(|| format!("p{}", node.a), str::to_owned)
        } else if let Some(local) = module.local_name(arena.fn_def_id, nid) {
            local.to_owned()
        } else {
            format!("v{nid}")
        };
        node_names.insert(nid, name);
    }

    let resolve = |names: &BTreeMap<u32, String>, id: u32| -> String {
        names.get(&id).cloned().unwrap_or_else(|| format!("v{id}"))
    };

    let mut facts = Vec::new();
    for (idx, &node) in arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else {
            continue;
        };
        let nid = idx as u32;
        let lhs = resolve(&node_names, nid);
        let enc = node.meta_decoded().operand_enc();
        match op {
            OpCode::ConstInt => {
                let val = match enc {
                    OperandEnc::Imm64 => node.imm64().map(|v| v as i64),
                    OperandEnc::Inline3 => Some(i64::from(node.a as i32)),
                    _ => None,
                };
                if let Some(v) = val {
                    facts.push(format!("{lhs} == {v}"));
                }
            }
            OpCode::IAdd => {
                let (a, b) = (resolve(&node_names, node.a), resolve(&node_names, node.b));
                facts.push(format!("{lhs} == ({a} + {b})"));
            }
            OpCode::ISub => {
                let (a, b) = (resolve(&node_names, node.a), resolve(&node_names, node.b));
                facts.push(format!("{lhs} == ({a} - {b})"));
            }
            OpCode::IMul => {
                let (a, b) = (resolve(&node_names, node.a), resolve(&node_names, node.b));
                facts.push(format!("{lhs} == ({a} * {b})"));
            }
            OpCode::ICmp => {
                let pred = match CmpPred::from_u32(node.c) {
                    Some(CmpPred::Eq) => "==",
                    Some(CmpPred::Ne) => "!=",
                    Some(CmpPred::LtS | CmpPred::LtU) => "<",
                    Some(CmpPred::LeS | CmpPred::LeU) => "<=",
                    Some(CmpPred::GtS | CmpPred::GtU) => ">",
                    Some(CmpPred::GeS | CmpPred::GeU) => ">=",
                    None => continue,
                };
                let (a, b) = (resolve(&node_names, node.a), resolve(&node_names, node.b));
                facts.push(format!("{lhs} == ({a} {pred} {b})"));
            }
            OpCode::StructNew => {
                let ty_id = arena.types.get(idx).copied();
                let ty_name = ty_id
                    .and_then(|t| module.type_by_id(t))
                    .map_or("Record", |t| t.name.as_str());
                let field_defs = ty_id.and_then(|t| module.fields_of(t));
                let inline_ops = [node.a, node.b, node.c];
                let raw_ops: &[u32] = if enc == OperandEnc::ExtSlice {
                    arena.ext_slice(node.a, node.b).unwrap_or(&[])
                } else {
                    let count = field_defs
                        .map_or(3, |fs| fs.len().min(3))
                        .min(inline_ops.len());
                    &inline_ops[..count]
                };
                let mut pairs = Vec::with_capacity(raw_ops.len());
                for (f_idx, &val_id) in raw_ops.iter().enumerate() {
                    let fname = field_defs
                        .and_then(|fs| fs.get(f_idx))
                        .map_or_else(|| format!("f{f_idx}"), |(n, _)| n.clone());
                    let val_name = resolve(&node_names, val_id);
                    pairs.push(format!("{fname}: {val_name}"));
                    facts.push(format!("{lhs}.{fname} == {val_name}"));
                }
                facts.push(format!("{lhs} == {ty_name}({})", pairs.join(", ")));
            }
            OpCode::StructProj => {
                let base = resolve(&node_names, node.a);
                let field_label = arena
                    .types
                    .get(node.a as usize)
                    .copied()
                    .and_then(|t| module.fields_of(t))
                    .and_then(|fs| fs.get(node.b as usize))
                    .map_or_else(|| format!("f{}", node.b), |(n, _)| n.clone());
                facts.push(format!("{lhs} == {base}.{field_label}"));
            }
            OpCode::ConstBool => {
                facts.push(format!("{lhs} == {}", if node.a != 0 { "true" } else { "false" }));
            }
            OpCode::ConstUnit | OpCode::ZeroInit => {
                facts.push(format!("{lhs} == 0"));
            }
            OpCode::INeg => {
                let a = resolve(&node_names, node.a);
                facts.push(format!("{lhs} == (0 - {a})"));
            }
            OpCode::IDivS | OpCode::IDivU => {
                let (a, b) = (resolve(&node_names, node.a), resolve(&node_names, node.b));
                facts.push(format!("{lhs} == ({a} / {b})"));
            }
            OpCode::IRemS | OpCode::IRemU => {
                let (a, b) = (resolve(&node_names, node.a), resolve(&node_names, node.b));
                facts.push(format!("{lhs} == ({a} % {b})"));
            }
            OpCode::Select | OpCode::CtSelect => {
                let (c, t, f_val) = (
                    resolve(&node_names, node.a),
                    resolve(&node_names, node.b),
                    resolve(&node_names, node.c),
                );
                facts.push(format!("{lhs} == (when {c} {{ {t} }} else {{ {f_val} }})"));
            }
            OpCode::TupleNew => {
                let inline_ops = [node.a, node.b, node.c];
                let raw_ops: &[u32] = if enc == OperandEnc::ExtSlice {
                    arena.ext_slice(node.a, node.b).unwrap_or(&[])
                } else {
                    &inline_ops
                };
                let mut elems = Vec::with_capacity(raw_ops.len());
                for (f_idx, &val_id) in raw_ops.iter().enumerate() {
                    if val_id == gift_ir::upq::NodeId::NONE.raw() {
                        continue;
                    }
                    let val_name = resolve(&node_names, val_id);
                    facts.push(format!("{lhs}.f{f_idx} == {val_name}"));
                    elems.push(val_name);
                }
                facts.push(format!("{lhs} == Tuple({})", elems.join(", ")));
            }
            OpCode::TupleProj => {
                let base = resolve(&node_names, node.a);
                facts.push(format!("{lhs} == {base}.f{}", node.b));
            }
            OpCode::EnumNew => {
                facts.push(format!("{lhs}.tag == {}", node.a));
            }
            OpCode::EnumTag => {
                let base = resolve(&node_names, node.a);
                facts.push(format!("{lhs} == {base}.tag"));
            }
            OpCode::EnumPayload => {
                let base = resolve(&node_names, node.a);
                facts.push(format!("{lhs} == {base}.payload"));
            }
            // Control-flow, call, and parameter/SSA structural opcodes (not scalar equations).
            OpCode::Nop
            | OpCode::Param
            | OpCode::Phi
            | OpCode::Jump
            | OpCode::Branch
            | OpCode::Switch
            | OpCode::Return
            | OpCode::Call
            | OpCode::TailCall
            | OpCode::CallIndirect
            | OpCode::Trap
            | OpCode::Unreachable
            // Bitwise, narrowing/widening casts, floats, and symbol constants (uninterpreted in QF_LIA summary).
            | OpCode::ConstFloat
            | OpCode::ConstSym
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::IntToFloat
            | OpCode::FloatToInt
            | OpCode::FAdd
            | OpCode::FSub
            | OpCode::FMul
            | OpCode::FDiv
            | OpCode::FNeg
            | OpCode::FRem
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::BitNot
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS
            | OpCode::FCmp
            // Memory, borrow/loan, Perceus, collections, and closure opcodes (uninterpreted in pure SSA summary).
            | OpCode::StackSlot
            | OpCode::Load
            | OpCode::Store
            | OpCode::FieldAddr
            | OpCode::IndexAddr
            | OpCode::BorrowShared
            | OpCode::BorrowMut
            | OpCode::EndLoan
            | OpCode::Alloc
            | OpCode::Dup
            | OpCode::Drop
            | OpCode::DropReuse
            | OpCode::ReuseConstruct
            | OpCode::CowCheck
            | OpCode::MemCopy
            | OpCode::Fence
            | OpCode::ArrayNew
            | OpCode::SliceNew
            | OpCode::SliceLen
            | OpCode::SliceGet
            | OpCode::SliceSet
            | OpCode::ClosureNew
            | OpCode::ClosureEnv
            // Effect handlers, evidence, zones, proof/cost ghost opcodes, and SIMD vectors.
            | OpCode::EffPerform
            | OpCode::EffHandle
            | OpCode::EffResume
            | OpCode::EffAbort
            | OpCode::EvidenceGet
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::EpochBarrier
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::CtDeclassify
            | OpCode::ZoneBridge
            | OpCode::VecSplat
            | OpCode::VecLoad
            | OpCode::VecStore
            | OpCode::VecBinOp
            | OpCode::VecReduce
            | OpCode::VecShuffle => {}
        }
    }
    facts
}

/// Compiles all `always` / `keep` / `never` contracts in `module` into non-tautological
/// SMT-LIB2 verification obligations and AARA cost constraints.
///
/// # Errors
/// Returns [`VcGenError::UnsupportedContractKind`] if a clause kind is not one of
/// `always`, `keep`, or `never`, [`VcGenError::EmptyExpression`] if a clause body is
/// blank, or [`VcGenError::ParseError`] if any contract expression fails to parse.
pub fn compile_module_contracts_to_vc(module: &UpqModule) -> Result<CompiledModuleVc, VcGenError> {
    let mut parsed: Vec<(u32, ContractKind, String, String, Term)> =
        Vec::with_capacity(module.contracts.len());
    let mut all_var_sorts = BTreeMap::new();
    let mut module_premises = Vec::new();

    for (idx, contract) in module.contracts.iter().enumerate() {
        let label = contract
            .name
            .clone()
            .unwrap_or_else(|| format!("contract_{idx}"));
        let Some(kind) = ContractKind::parse(&contract.kind) else {
            return Err(VcGenError::UnsupportedContractKind {
                label,
                kind: contract.kind.clone(),
            });
        };
        let expr_trimmed = contract.expr_src.trim();
        if expr_trimmed.is_empty() {
            return Err(VcGenError::EmptyExpression { label });
        }
        let raw_term =
            parse_contract_expr(expr_trimmed).map_err(|detail| VcGenError::ParseError {
                label: label.clone(),
                expr_src: expr_trimmed.to_owned(),
                detail,
            })?;
        collect_var_sorts(&raw_term, true, &mut all_var_sorts);
        let goal = match kind {
            ContractKind::Always => {
                module_premises.push(raw_term.clone());
                raw_term
            }
            ContractKind::Keep => raw_term,
            ContractKind::Never => negate_term_nnf(&raw_term),
        };
        parsed.push((idx as u32, kind, label, expr_trimmed.to_owned(), goal));
    }

    let mut obligations = Vec::with_capacity(parsed.len());
    for (contract_id, kind, label, expr_src, goal) in parsed {
        let mut var_sorts = BTreeMap::new();
        let premises: Vec<Term> = match kind {
            ContractKind::Always => module_premises.clone(),
            ContractKind::Keep | ContractKind::Never => module_premises.clone(),
        };
        for p in &premises {
            collect_var_sorts(p, true, &mut var_sorts);
        }
        collect_var_sorts(&goal, true, &mut var_sorts);

        let mut smt_script = SmtScript::new(SmtLogic::QfLia);
        for (name, sort) in &var_sorts {
            smt_script.declare_const(name.clone(), sort.clone());
        }
        for p in &premises {
            smt_script.assert(p.clone());
        }

        obligations.push(VcObligation {
            contract_id,
            kind,
            label,
            expr_src,
            var_sorts,
            premises,
            goal,
            smt_script,
        });
    }

    let aara_constraints = extract_aara_constraints(module);
    Ok(CompiledModuleVc {
        module_name: module.name.clone(),
        premises: module_premises,
        obligations,
        var_sorts: all_var_sorts,
        aara_constraints,
    })
}

const MAX_FALLBACK_SEARCH_VARS: usize = 8;
const MAX_FALLBACK_EVALS: usize = 4096;

fn flatten_conjuncts<'a>(terms: &'a [Term], out: &mut Vec<&'a Term>) {
    for term in terms {
        if let Term::And(items) = term {
            flatten_conjuncts(items, out);
        } else {
            out.push(term);
        }
    }
}

fn collect_term_vars(term: &Term, out: &mut BTreeSet<String>) {
    match term {
        Term::ConstBool(_) | Term::ConstInt(_) => {}
        Term::Var(name) => {
            out.insert(name.clone());
        }
        Term::Not(a) => collect_term_vars(a, out),
        Term::And(xs) | Term::Or(xs) | Term::Add(xs) => {
            for x in xs {
                collect_term_vars(x, out);
            }
        }
        Term::Implies(a, b)
        | Term::Eq(a, b)
        | Term::Lt(a, b)
        | Term::Le(a, b)
        | Term::Sub(a, b)
        | Term::Mul(a, b)
        | Term::Select(a, b) => {
            collect_term_vars(a, out);
            collect_term_vars(b, out);
        }
        Term::Ite(a, b, c) | Term::Store(a, b, c) => {
            collect_term_vars(a, out);
            collect_term_vars(b, out);
            collect_term_vars(c, out);
        }
    }
}

fn collect_term_consts(term: &Term, out: &mut BTreeSet<i64>) {
    match term {
        Term::ConstInt(v) => {
            out.insert(*v);
        }
        Term::ConstBool(_) | Term::Var(_) => {}
        Term::Not(a) => collect_term_consts(a, out),
        Term::And(xs) | Term::Or(xs) | Term::Add(xs) => {
            for x in xs {
                collect_term_consts(x, out);
            }
        }
        Term::Implies(a, b)
        | Term::Eq(a, b)
        | Term::Lt(a, b)
        | Term::Le(a, b)
        | Term::Sub(a, b)
        | Term::Mul(a, b)
        | Term::Select(a, b) => {
            collect_term_consts(a, out);
            collect_term_consts(b, out);
        }
        Term::Ite(a, b, c) | Term::Store(a, b, c) => {
            collect_term_consts(a, out);
            collect_term_consts(b, out);
            collect_term_consts(c, out);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn term_has_nonlinear_mul(term: &Term) -> bool {
    match term {
        Term::ConstBool(_) | Term::ConstInt(_) | Term::Var(_) => false,
        Term::Not(a) => term_has_nonlinear_mul(a),
        Term::And(xs) | Term::Or(xs) | Term::Add(xs) => xs.iter().any(term_has_nonlinear_mul),
        Term::Implies(a, b)
        | Term::Eq(a, b)
        | Term::Lt(a, b)
        | Term::Le(a, b)
        | Term::Sub(a, b)
        | Term::Select(a, b) => term_has_nonlinear_mul(a) || term_has_nonlinear_mul(b),
        Term::Mul(a, b) => match (a.as_ref(), b.as_ref()) {
            (Term::ConstInt(_), other) | (other, Term::ConstInt(_)) => {
                term_has_nonlinear_mul(other)
            }
            _ => true,
        },
        Term::Ite(a, b, c) | Term::Store(a, b, c) => {
            term_has_nonlinear_mul(a) || term_has_nonlinear_mul(b) || term_has_nonlinear_mul(c)
        }
    }
}

fn extract_derived_vars(script: &SmtScript) -> Vec<(String, Sort, Term)> {
    let mut conjuncts = Vec::new();
    flatten_conjuncts(&script.assertions, &mut conjuncts);

    let mut candidates: BTreeMap<String, (Sort, Term, BTreeSet<String>)> = BTreeMap::new();
    for term in conjuncts {
        let Term::Eq(lhs, rhs) = term else {
            continue;
        };
        let pair = match (lhs.as_ref(), rhs.as_ref()) {
            (Term::Var(a), Term::Var(b)) if a != b => {
                if a > b {
                    Some((a.as_str(), rhs.as_ref()))
                } else {
                    Some((b.as_str(), lhs.as_ref()))
                }
            }
            (Term::Var(v), expr) | (expr, Term::Var(v)) => Some((v.as_str(), expr)),
            _ => None,
        };
        let Some((var_name, expr)) = pair else {
            continue;
        };
        if candidates.contains_key(var_name) {
            continue;
        }
        let Some(sort) = script.decls.get(var_name) else {
            continue;
        };
        if !matches!(sort, Sort::Int | Sort::Bool) {
            continue;
        }
        let mut deps = BTreeSet::new();
        collect_term_vars(expr, &mut deps);
        if deps.contains(var_name) {
            continue;
        }
        candidates.insert(var_name.to_owned(), (sort.clone(), expr.clone(), deps));
    }

    let mut ordered = Vec::new();
    loop {
        let ready: Vec<String> = candidates
            .iter()
            .filter(|(_, (_, _, deps))| deps.iter().all(|d| !candidates.contains_key(d)))
            .map(|(k, _)| k.clone())
            .collect();
        if ready.is_empty() {
            break;
        }
        for name in ready {
            if let Some((sort, expr, _)) = candidates.remove(&name) {
                ordered.push((name, sort, expr));
            }
        }
    }
    ordered
}

fn apply_derived_and_verify(
    model: &mut Model,
    derived: &[(String, Sort, Term)],
    assertions: &[Term],
) -> bool {
    for (name, sort, expr) in derived {
        match (sort, model.eval_term(expr)) {
            (Sort::Int, Some(EvalValue::Int(val))) => {
                let Ok(val_i64) = i64::try_from(val) else {
                    return false;
                };
                model.ints.insert(name.clone(), val_i64);
            }
            (Sort::Bool, Some(EvalValue::Bool(b))) => {
                model.bools.insert(name.clone(), b);
            }
            _ => return false,
        }
    }
    model.verifies_all(assertions)
}

fn run_bounded_domain_pass(
    search_vars: &[(String, Sort)],
    tail_vars: &[(String, Sort)],
    derived: &[(String, Sort, Term)],
    assertions: &[Term],
    int_domain: &[i64],
    evals: &mut usize,
    budget: &mut VerifyBudget,
) -> Option<Model> {
    const BOOL_DOMAIN: [bool; 2] = [false, true];
    let mut model = Model::default();
    for (name, sort) in tail_vars {
        match sort {
            Sort::Bool => {
                model.bools.insert(name.clone(), false);
            }
            Sort::Int => {
                model.ints.insert(name.clone(), 0);
            }
            _ => {}
        }
    }

    if search_vars.is_empty() {
        if *evals >= MAX_FALLBACK_EVALS || budget.charge_ops(1).is_err() {
            return None;
        }
        *evals += 1;
        return apply_derived_and_verify(&mut model, derived, assertions).then_some(model);
    }

    let radices: Vec<usize> = search_vars
        .iter()
        .map(|(_, sort)| match sort {
            Sort::Bool => BOOL_DOMAIN.len(),
            Sort::Int => int_domain.len(),
            _ => 1,
        })
        .collect();
    let mut indices = vec![0usize; search_vars.len()];

    loop {
        if *evals >= MAX_FALLBACK_EVALS || budget.charge_ops(1).is_err() {
            return None;
        }
        *evals += 1;
        for (i, (name, sort)) in search_vars.iter().enumerate() {
            match sort {
                Sort::Bool => {
                    model.bools.insert(name.clone(), BOOL_DOMAIN[indices[i]]);
                }
                Sort::Int => {
                    model.ints.insert(name.clone(), int_domain[indices[i]]);
                }
                _ => {}
            }
        }
        if apply_derived_and_verify(&mut model, derived, assertions) {
            return Some(model);
        }

        let mut carry = true;
        for i in (0..indices.len()).rev() {
            indices[i] += 1;
            if indices[i] < radices[i] {
                carry = false;
                break;
            }
            indices[i] = 0;
        }
        if carry {
            return None;
        }
    }
}

const MAX_LINEAR_MODEL_VARS: usize = 64;
const MAX_LINEAR_PROPAGATION_ROUNDS: usize = 64;

fn collect_normalized_literals<'a>(
    term: &'a Term,
    polarity: bool,
    out: &mut Vec<(bool, &'a Term)>,
) {
    match (polarity, term) {
        (true, Term::And(xs)) => {
            for x in xs {
                collect_normalized_literals(x, true, out);
            }
        }
        (false, Term::Or(xs)) => {
            for x in xs {
                collect_normalized_literals(x, false, out);
            }
        }
        (false, Term::Implies(a, b)) => {
            collect_normalized_literals(a, true, out);
            collect_normalized_literals(b, false, out);
        }
        (_, Term::Not(inner)) => collect_normalized_literals(inner, !polarity, out),
        _ => out.push((polarity, term)),
    }
}

fn eval_int_val(model: &Model, term: &Term) -> Option<i128> {
    match model.eval_term(term)? {
        EvalValue::Int(n) => Some(n),
        EvalValue::Bool(_) => None,
    }
}

fn tighten_lower(bounds: &mut BTreeMap<String, i64>, var: &str, bound: i64) {
    bounds
        .entry(var.to_owned())
        .and_modify(|cur| {
            if bound > *cur {
                *cur = bound;
            }
        })
        .or_insert(bound);
}

fn tighten_upper(bounds: &mut BTreeMap<String, i64>, var: &str, bound: i64) {
    bounds
        .entry(var.to_owned())
        .and_modify(|cur| {
            if bound < *cur {
                *cur = bound;
            }
        })
        .or_insert(bound);
}

fn in_bounds(
    var: &str,
    val: i64,
    lower: &BTreeMap<String, i64>,
    upper: &BTreeMap<String, i64>,
) -> bool {
    lower.get(var).is_none_or(|&lo| val >= lo) && upper.get(var).is_none_or(|&hi| val <= hi)
}

fn collect_linear_coeffs(term: &Term, scale: i128, coeffs: &mut BTreeMap<String, i128>) -> bool {
    match term {
        Term::ConstInt(_) => true,
        Term::Var(name) => {
            let entry = coeffs.entry(name.clone()).or_insert(0);
            let Some(next) = entry.checked_add(scale) else {
                return false;
            };
            *entry = next;
            true
        }
        Term::Add(xs) => xs.iter().all(|x| collect_linear_coeffs(x, scale, coeffs)),
        Term::Sub(a, b) => {
            let Some(neg) = scale.checked_neg() else {
                return false;
            };
            collect_linear_coeffs(a, scale, coeffs) && collect_linear_coeffs(b, neg, coeffs)
        }
        Term::Mul(a, b) => match (a.as_ref(), b.as_ref()) {
            (Term::ConstInt(k), other) | (other, Term::ConstInt(k)) => {
                let Some(next) = scale.checked_mul(i128::from(*k)) else {
                    return false;
                };
                collect_linear_coeffs(other, next, coeffs)
            }
            _ => false,
        },
        _ => false,
    }
}

fn extract_ineq(polarity: bool, lit: &Term) -> Option<(bool, &Term, &Term)> {
    match (polarity, lit) {
        (true, Term::Lt(a, b)) => Some((true, a.as_ref(), b.as_ref())),
        (true, Term::Le(a, b)) => Some((false, a.as_ref(), b.as_ref())),
        (false, Term::Lt(a, b)) => Some((false, b.as_ref(), a.as_ref())),
        (false, Term::Le(a, b)) => Some((true, b.as_ref(), a.as_ref())),
        _ => None,
    }
}

fn propagate_and_solve_linear_model(
    script: &SmtScript,
    derived: &[(String, Sort, Term)],
    derived_names: &BTreeSet<&str>,
    budget: &mut VerifyBudget,
) -> Option<Model> {
    if script.decls.len() > MAX_LINEAR_MODEL_VARS {
        return None;
    }

    let mut literals = Vec::new();
    for assertion in &script.assertions {
        collect_normalized_literals(assertion, true, &mut literals);
    }

    let mut model = Model::default();
    for (name, sort) in &script.decls {
        match sort {
            Sort::Bool => {
                model.bools.insert(name.clone(), false);
            }
            Sort::Int => {
                model.ints.insert(name.clone(), 0);
            }
            _ => {}
        }
    }

    let mut lower: BTreeMap<String, i64> = BTreeMap::new();
    let mut upper: BTreeMap<String, i64> = BTreeMap::new();
    let mut fixed_bools: BTreeMap<String, bool> = BTreeMap::new();

    for &(pol, lit) in &literals {
        match (pol, lit) {
            (p, Term::Var(v)) if script.decls.get(v) == Some(&Sort::Bool) => {
                fixed_bools.insert(v.clone(), p);
                model.bools.insert(v.clone(), p);
            }
            (p, Term::Eq(a, b)) => match (a.as_ref(), b.as_ref()) {
                (Term::Var(v), Term::ConstBool(val)) | (Term::ConstBool(val), Term::Var(v))
                    if script.decls.get(v) == Some(&Sort::Bool) =>
                {
                    let target = if p { *val } else { !*val };
                    fixed_bools.insert(v.clone(), target);
                    model.bools.insert(v.clone(), target);
                }
                (Term::Var(v), Term::ConstInt(c)) | (Term::ConstInt(c), Term::Var(v))
                    if p && script.decls.get(v) == Some(&Sort::Int) =>
                {
                    tighten_lower(&mut lower, v, *c);
                    tighten_upper(&mut upper, v, *c);
                }
                _ => {}
            },
            _ => {
                if let Some((strict, lhs, rhs)) = extract_ineq(pol, lit) {
                    match (lhs, rhs) {
                        (Term::ConstInt(c), Term::Var(v))
                            if script.decls.get(v) == Some(&Sort::Int) =>
                        {
                            let lo = if strict { c.saturating_add(1) } else { *c };
                            tighten_lower(&mut lower, v, lo);
                        }
                        (Term::Var(v), Term::ConstInt(c))
                            if script.decls.get(v) == Some(&Sort::Int) =>
                        {
                            let hi = if strict { c.saturating_sub(1) } else { *c };
                            tighten_upper(&mut upper, v, hi);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    for (name, sort) in &script.decls {
        if *sort != Sort::Int || derived_names.contains(name.as_str()) {
            continue;
        }
        let init_val = match (lower.get(name), upper.get(name)) {
            (Some(&lo), Some(&hi)) if lo <= hi => lo,
            (Some(&lo), _) => lo,
            (None, Some(&hi)) => hi,
            (None, None) => 0,
        };
        model.ints.insert(name.clone(), init_val);
    }

    if apply_derived_and_verify(&mut model, derived, &script.assertions) {
        return Some(model);
    }

    for _round in 0..MAX_LINEAR_PROPAGATION_ROUNDS {
        if budget.charge_ops(1).is_err() {
            return None;
        }
        let mut changed = false;

        for &(pol, lit) in &literals {
            if let Some((strict, lhs, rhs)) = extract_ineq(pol, lit) {
                if let (Some(lv), Some(rv)) = (eval_int_val(&model, lhs), eval_int_val(&model, rhs))
                {
                    let need = if strict { 1i128 } else { 0i128 };
                    if lv + need > rv {
                        let delta = lv + need - rv;
                        let mut coeffs = BTreeMap::new();
                        if collect_linear_coeffs(rhs, 1, &mut coeffs)
                            && collect_linear_coeffs(lhs, -1, &mut coeffs)
                        {
                            for (var, &coeff) in &coeffs {
                                if coeff == 0 || derived_names.contains(var.as_str()) {
                                    continue;
                                }
                                let Some(&cur) = model.ints.get(var) else {
                                    continue;
                                };
                                let next_val = if coeff > 0 {
                                    let step = (delta + coeff - 1) / coeff;
                                    i128::from(cur)
                                        .checked_add(step)
                                        .and_then(|v| i64::try_from(v).ok())
                                } else {
                                    let step = (delta + (-coeff) - 1) / (-coeff);
                                    i128::from(cur)
                                        .checked_sub(step)
                                        .and_then(|v| i64::try_from(v).ok())
                                };
                                if let Some(cand) = next_val
                                    && cand != cur
                                    && in_bounds(var, cand, &lower, &upper)
                                {
                                    model.ints.insert(var.clone(), cand);
                                    changed = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            } else if let (true, Term::Eq(lhs, rhs)) = (pol, lit) {
                if let (Some(lv), Some(rv)) = (eval_int_val(&model, lhs), eval_int_val(&model, rhs))
                {
                    if lv != rv {
                        let diff = rv - lv;
                        let mut coeffs = BTreeMap::new();
                        if collect_linear_coeffs(lhs, 1, &mut coeffs)
                            && collect_linear_coeffs(rhs, -1, &mut coeffs)
                        {
                            let mut adjusted = false;
                            for (var, &coeff) in &coeffs {
                                if coeff == 0
                                    || diff % coeff != 0
                                    || derived_names.contains(var.as_str())
                                {
                                    continue;
                                }
                                let Some(&cur) = model.ints.get(var) else {
                                    continue;
                                };
                                let step = diff / coeff;
                                if let Some(cand) = i128::from(cur)
                                    .checked_add(step)
                                    .and_then(|v| i64::try_from(v).ok())
                                    && cand != cur
                                    && in_bounds(var, cand, &lower, &upper)
                                {
                                    model.ints.insert(var.clone(), cand);
                                    changed = true;
                                    adjusted = true;
                                    break;
                                }
                            }
                            if !adjusted {
                                for (var, &coeff) in &coeffs {
                                    if coeff == 0 || derived_names.contains(var.as_str()) {
                                        continue;
                                    }
                                    let Some(&cur) = model.ints.get(var) else {
                                        continue;
                                    };
                                    let step = if (diff > 0) == (coeff > 0) {
                                        1i64
                                    } else {
                                        -1i64
                                    };
                                    if let Some(cand) = cur.checked_add(step)
                                        && in_bounds(var, cand, &lower, &upper)
                                    {
                                        model.ints.insert(var.clone(), cand);
                                        changed = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                } else if let (Term::Var(a), Term::Var(b)) = (lhs.as_ref(), rhs.as_ref())
                    && script.decls.get(a) == Some(&Sort::Bool)
                    && script.decls.get(b) == Some(&Sort::Bool)
                {
                    let va = model.bools.get(a).copied().unwrap_or(false);
                    let vb = model.bools.get(b).copied().unwrap_or(false);
                    if va != vb {
                        if !fixed_bools.contains_key(b) && !derived_names.contains(b.as_str()) {
                            model.bools.insert(b.clone(), va);
                            changed = true;
                        } else if !fixed_bools.contains_key(a)
                            && !derived_names.contains(a.as_str())
                        {
                            model.bools.insert(a.clone(), vb);
                            changed = true;
                        }
                    }
                }
            } else if let (false, Term::Eq(lhs, rhs)) = (pol, lit)
                && model.eval_term(lhs).is_some()
                && model.eval_term(lhs) == model.eval_term(rhs)
            {
                let mut vars = BTreeSet::new();
                collect_term_vars(lhs, &mut vars);
                collect_term_vars(rhs, &mut vars);
                for var in vars {
                    if derived_names.contains(var.as_str()) {
                        continue;
                    }
                    if let Some(&cur) = model.ints.get(&var) {
                        let mut nudged = false;
                        for step in [1i64, -1] {
                            if let Some(cand) = cur.checked_add(step)
                                && in_bounds(&var, cand, &lower, &upper)
                            {
                                model.ints.insert(var.clone(), cand);
                                if model.eval_term(lhs) != model.eval_term(rhs) {
                                    changed = true;
                                    nudged = true;
                                    break;
                                }
                                model.ints.insert(var.clone(), cur);
                            }
                        }
                        if nudged {
                            break;
                        }
                    } else if let Some(&cur) = model.bools.get(&var)
                        && !fixed_bools.contains_key(&var)
                    {
                        model.bools.insert(var.clone(), !cur);
                        if model.eval_term(lhs) != model.eval_term(rhs) {
                            changed = true;
                            break;
                        }
                        model.bools.insert(var.clone(), cur);
                    }
                }
            }
        }

        if apply_derived_and_verify(&mut model, derived, &script.assertions) {
            return Some(model);
        }
        if !changed {
            break;
        }
    }

    None
}

fn search_bounded_model(script: &SmtScript, budget: &mut VerifyBudget) -> Option<Model> {
    const BASE_INTS: [i64; 4] = [0, 1, 2, -1];
    let derived = extract_derived_vars(script);
    let derived_names: BTreeSet<&str> = derived.iter().map(|(n, _, _)| n.as_str()).collect();

    if let Some(model) = propagate_and_solve_linear_model(script, &derived, &derived_names, budget)
    {
        return Some(model);
    }

    let free_vars: Vec<(String, Sort)> = script
        .decls
        .iter()
        .filter(|(name, sort)| {
            !derived_names.contains(name.as_str()) && matches!(sort, Sort::Int | Sort::Bool)
        })
        .map(|(name, sort)| (name.clone(), sort.clone()))
        .collect();

    let split_at = free_vars.len().min(MAX_FALLBACK_SEARCH_VARS);
    let (search_vars, tail_vars) = free_vars.split_at(split_at);
    let mut evals = 0usize;

    if let Some(model) = run_bounded_domain_pass(
        search_vars,
        tail_vars,
        &derived,
        &script.assertions,
        &BASE_INTS,
        &mut evals,
        budget,
    ) {
        return Some(model);
    }

    if evals < MAX_FALLBACK_EVALS {
        let mut consts = BTreeSet::new();
        for assertion in &script.assertions {
            collect_term_consts(assertion, &mut consts);
        }
        let mut extra_ints = vec![0i64, 1, -1];
        for c in consts {
            for candidate in [c, c.saturating_add(1), c.saturating_sub(1)] {
                if !extra_ints.contains(&candidate) && extra_ints.len() < 6 {
                    extra_ints.push(candidate);
                }
            }
        }
        if extra_ints.iter().any(|v| !BASE_INTS.contains(v))
            && let Some(model) = run_bounded_domain_pass(
                search_vars,
                tail_vars,
                &derived,
                &script.assertions,
                &extra_ints,
                &mut evals,
                budget,
            )
        {
            return Some(model);
        }
    }

    None
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, PartialEq, Eq)]
enum SexpTok {
    LParen,
    RParen,
    Atom(String),
}

#[cfg(not(target_arch = "wasm32"))]
fn tokenize_sexp(src: &str) -> Vec<SexpTok> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut toks = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b';' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'(' {
            toks.push(SexpTok::LParen);
            i += 1;
            continue;
        }
        if b == b')' {
            toks.push(SexpTok::RParen);
            i += 1;
            continue;
        }
        if b == b'|' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != b'|' {
                i += 1;
            }
            let atom = src.get(start..i).unwrap_or("").to_owned();
            if i < bytes.len() && bytes[i] == b'|' {
                i += 1;
            }
            toks.push(SexpTok::Atom(atom));
            continue;
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'('
            && bytes[i] != b')'
        {
            i += 1;
        }
        if let Some(atom) = src.get(start..i) {
            toks.push(SexpTok::Atom(atom.to_owned()));
        }
    }
    toks
}

#[cfg(not(target_arch = "wasm32"))]
fn try_z3_fallback(script: &SmtScript) -> Option<Model> {
    let mut smt_script = script.clone();
    smt_script.produce_proofs = false;
    smt_script.produce_models = true;
    let mut smt2 = smt_script.emit_smt2();
    if script.assertions.iter().any(term_has_nonlinear_mul) {
        smt2 = smt2.replacen("(set-logic QF_LIA)", "(set-logic QF_NIA)", 1);
    }
    smt2.push_str("(get-model)\n");

    const Z3_FALLBACK_TIMEOUT: Duration = Duration::from_millis(5_000);
    let mut child = Command::new("z3")
        .args([
            "-in",
            "-smt2",
            "-T:5",
            "rlimit=50000",
            "sat.random_seed=0",
            "smt.random_seed=0",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(smt2.as_bytes());
    }
    let stdout_pipe = child.stdout.take();
    let stdout_handle = thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = pipe.read_to_string(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + Z3_FALLBACK_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_handle.join();
                return None;
            }
        }
    }?;
    if !status.success() {
        let _ = stdout_handle.join();
        return None;
    }
    let stdout = stdout_handle.join().ok()?;
    let first_line = stdout.lines().find(|l| !l.trim().is_empty())?.trim();
    if first_line != "sat" {
        return None;
    }

    let mut model = Model::default();
    for (name, sort) in &script.decls {
        match sort {
            Sort::Bool => {
                model.bools.insert(name.clone(), false);
            }
            Sort::Int => {
                model.ints.insert(name.clone(), 0);
            }
            _ => {}
        }
    }

    let toks = tokenize_sexp(&stdout);
    let mut i = 0usize;
    while i + 6 < toks.len() {
        if toks[i] == SexpTok::LParen
            && matches!(&toks[i + 1], SexpTok::Atom(kw) if kw == "define-fun")
            && toks[i + 3] == SexpTok::LParen
            && toks[i + 4] == SexpTok::RParen
            && let (SexpTok::Atom(name), SexpTok::Atom(sort)) = (&toks[i + 2], &toks[i + 5])
        {
            let unquoted = name
                .strip_prefix('|')
                .and_then(|s| s.strip_suffix('|'))
                .unwrap_or(name);
            if sort == "Int" {
                if let Some(SexpTok::Atom(num)) = toks.get(i + 6) {
                    if let Ok(v) = num.parse::<i64>() {
                        model.ints.insert(unquoted.to_string(), v);
                    }
                } else if toks.get(i + 6) == Some(&SexpTok::LParen)
                    && matches!(toks.get(i + 7), Some(SexpTok::Atom(op)) if op == "-")
                    && let Some(SexpTok::Atom(num)) = toks.get(i + 8)
                    && let Some(v) = num
                        .parse::<i128>()
                        .ok()
                        .and_then(|n| i64::try_from(-n).ok())
                {
                    model.ints.insert(unquoted.to_string(), v);
                }
            } else if sort == "Bool"
                && let Some(SexpTok::Atom(val)) = toks.get(i + 6)
            {
                if val == "true" {
                    model.bools.insert(unquoted.to_string(), true);
                } else if val == "false" {
                    model.bools.insert(unquoted.to_string(), false);
                }
            }
        }
        i += 1;
    }

    model.verifies_all(&script.assertions).then_some(model)
}

#[cfg(target_arch = "wasm32")]
fn try_z3_fallback(_script: &SmtScript) -> Option<Model> {
    None
}

fn solve_sat_with_fallback(
    script: &SmtScript,
    engine: &BuiltinDecisionEngine,
    budget: &mut VerifyBudget,
) -> CheckSatResult {
    let primary = engine.check_sat(script, budget);
    if !matches!(
        primary,
        CheckSatResult::Unknown(UnknownReason::IncompleteTheory)
    ) {
        return primary;
    }
    if let Some(model) = search_bounded_model(script, budget)
        && model.verifies_all(&script.assertions)
    {
        return CheckSatResult::Sat(model);
    }
    if let Some(model) = try_z3_fallback(script)
        && model.verifies_all(&script.assertions)
    {
        return CheckSatResult::Sat(model);
    }
    let portfolio = SolverPortfolio::new(PortfolioConfig {
        external_timeout_ms: 5_000,
        ..PortfolioConfig::default()
    });
    let verdict = portfolio.prove_unsat(script, budget);
    if verdict.is_verified() {
        return CheckSatResult::Unsat(ProofTrace::default());
    }
    primary
}

/// Dual-witness anti-tautology checker (RFC-002 §2.1):
/// 1. Queries `SAT(P)` for a concrete premise-satisfiability witness `w_sat` (blocks vacuity).
/// 2. Queries `SAT(!G)` for a concrete violation-reachability witness `w_viol` (blocks tautology).
///
/// # Errors
/// Returns [`VcGenError::VacuousPremises`] if the premise set is unsatisfiable or
/// returns an unverified/unknown model, [`VcGenError::TautologicalGoal`] if `!goal` is
/// unsatisfiable (no violation witness `w_viol`), or [`VcGenError::BudgetExhausted`] if
/// either solver query exhausts `budget`.
pub fn verify_dual_witness_anti_tautology(
    ob: &VcObligation,
    engine: &BuiltinDecisionEngine,
    budget: &mut VerifyBudget,
) -> Result<DualWitnessCertificate, VcGenError> {
    // Witness 1: SAT(P) -> w_sat
    let w_sat = match solve_sat_with_fallback(&ob.smt_script, engine, budget) {
        CheckSatResult::Sat(model) => {
            if !model.verifies_all(&ob.smt_script.assertions) {
                return Err(VcGenError::VacuousPremises {
                    label: ob.label.clone(),
                    detail: String::from("candidate w_sat model failed independent evaluation"),
                });
            }
            model
        }
        CheckSatResult::Unsat(_) => {
            return Err(VcGenError::VacuousPremises {
                label: ob.label.clone(),
                detail: String::from("premise set P is unsatisfiable (no w_sat witness)"),
            });
        }
        CheckSatResult::Unknown(UnknownReason::BudgetExhausted(b)) => {
            return Err(VcGenError::BudgetExhausted {
                detail: format!("w_sat query exceeded budget: {b:?}"),
            });
        }
        CheckSatResult::Unknown(reason) => {
            return Err(VcGenError::VacuousPremises {
                label: ob.label.clone(),
                detail: format!("w_sat query returned unknown ({reason:?})"),
            });
        }
    };

    // Witness 2: SAT(!G) -> w_viol (independent of premises so tautologies like `1 + 1 == 2`
    // or `x == x` fail closed even when P is non-empty).
    let mut viol_script = SmtScript::new(SmtLogic::QfLia);
    for (name, sort) in &ob.var_sorts {
        viol_script.declare_const(name.clone(), sort.clone());
    }
    let neg_goal = negate_term_nnf(&ob.goal);
    viol_script.assert(neg_goal.clone());

    let w_viol = match solve_sat_with_fallback(&viol_script, engine, budget) {
        CheckSatResult::Sat(model) => {
            if !model.verifies_all(&[neg_goal]) {
                return Err(VcGenError::TautologicalGoal {
                    label: ob.label.clone(),
                    expr_src: ob.expr_src.clone(),
                });
            }
            model
        }
        CheckSatResult::Unsat(_) => {
            return Err(VcGenError::TautologicalGoal {
                label: ob.label.clone(),
                expr_src: ob.expr_src.clone(),
            });
        }
        CheckSatResult::Unknown(UnknownReason::BudgetExhausted(b)) => {
            return Err(VcGenError::BudgetExhausted {
                detail: format!("w_viol query exceeded budget: {b:?}"),
            });
        }
        CheckSatResult::Unknown(reason) => {
            return Err(VcGenError::VacuousPremises {
                label: ob.label.clone(),
                detail: format!("w_viol query returned unknown ({reason:?})"),
            });
        }
    };

    Ok(DualWitnessCertificate {
        contract_id: ob.contract_id,
        label: ob.label.clone(),
        w_sat,
        w_viol,
    })
}

/// Verifies module cost constraints against the AARA binomial potential kernel.
///
/// When `potential` is `None`, synthesizes the tightest linear potential `Φ(n) = q_0 + q_1 * C(n, 1)`
/// covering all extracted module base and step costs and verifies it through
/// [`verify_aara_binomial_cost_bound`].
///
/// # Errors
/// Returns [`VcGenError::AaraCostViolation`] if the supplied or synthesized binomial
/// potential fails to cover any extracted base or loop-step cost constraint.
pub fn verify_module_aara_potential(
    compiled: &CompiledModuleVc,
    potential: Option<&AaraBinomialPotential>,
) -> Result<AaraCostCertificate, VcGenError> {
    let synthesized;
    let pot = match potential {
        Some(p) => p,
        None => {
            let max_base = compiled
                .aara_constraints
                .iter()
                .filter(|c| !c.preserves_potential)
                .map(|c| c.step_cost.max(0))
                .max()
                .unwrap_or(0);
            let max_step = compiled
                .aara_constraints
                .iter()
                .filter(|c| c.preserves_potential)
                .map(|c| c.step_cost.max(0))
                .max()
                .unwrap_or(0);
            synthesized = if max_step > 0 {
                AaraBinomialPotential::new(vec![max_base, max_step])
            } else {
                AaraBinomialPotential::new(vec![max_base])
            };
            &synthesized
        }
    };
    let cert = verify_aara_binomial_cost_bound(pot, &compiled.aara_constraints);
    if !cert.verified {
        return Err(VcGenError::AaraCostViolation {
            detail: cert
                .violation
                .unwrap_or_else(|| String::from("potential check failed")),
        });
    }
    Ok(cert)
}

/// Computes a deterministic 32-bit FNV-1a symbol ID scoped to `(module_name, name)`.
pub fn sym_id_for_var(module_name: &str, name: &str) -> u32 {
    let digest = domain_hash_fields(
        HashDomain::Gfc3Vc,
        &[b"vc-var", module_name.as_bytes(), name.as_bytes()],
    );
    u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) & 0x0FFF_FFFF
}

fn lower_term_to_dag(
    emitter: &mut Gfc3Emitter,
    module_name: &str,
    var_sorts: &BTreeMap<String, Sort>,
    var_ids: &mut BTreeMap<String, u32>,
    term: &Term,
) -> Result<u32, VcGenError> {
    let map_err = |e: crate::gfc3_emit::EmitError| VcGenError::EmitFailed {
        detail: e.to_string(),
    };
    match term {
        Term::ConstBool(b) => emitter.intern_term(DagTerm::BoolConst(*b)).map_err(map_err),
        Term::ConstInt(v) => emitter.intern_term(DagTerm::I64Const(*v)).map_err(map_err),
        Term::Var(name) => {
            if let Some(&id) = var_ids.get(name) {
                return Ok(id);
            }
            let sort = match var_sorts.get(name) {
                Some(Sort::Bool) => TermSort::Bool,
                _ => TermSort::Int,
            };
            let id = emitter
                .intern_term(DagTerm::Var {
                    sort,
                    sym_id: sym_id_for_var(module_name, name),
                })
                .map_err(map_err)?;
            var_ids.insert(name.clone(), id);
            Ok(id)
        }
        Term::Not(inner) => {
            let child = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, inner)?;
            emitter.intern_term(DagTerm::Not(child)).map_err(map_err)
        }
        Term::Eq(lhs, rhs) => {
            let l = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, lhs)?;
            let r = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, rhs)?;
            emitter.intern_term(DagTerm::Eq(l, r)).map_err(map_err)
        }
        Term::Le(lhs, rhs) => {
            let l = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, lhs)?;
            let r = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, rhs)?;
            emitter.intern_term(DagTerm::Le(l, r)).map_err(map_err)
        }
        Term::Lt(lhs, rhs) => {
            let l = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, lhs)?;
            let one = emitter.intern_term(DagTerm::I64Const(1)).map_err(map_err)?;
            let l_plus_1 = emitter.intern_term(DagTerm::Add(l, one)).map_err(map_err)?;
            let r = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, rhs)?;
            emitter
                .intern_term(DagTerm::Le(l_plus_1, r))
                .map_err(map_err)
        }
        Term::Add(items) => {
            let Some((first, rest)) = items.split_first() else {
                return emitter.intern_term(DagTerm::I64Const(0)).map_err(map_err);
            };
            let mut acc = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, first)?;
            for item in rest {
                let rhs = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, item)?;
                acc = emitter
                    .intern_term(DagTerm::Add(acc, rhs))
                    .map_err(map_err)?;
            }
            Ok(acc)
        }
        Term::Sub(lhs, rhs) => {
            let l = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, lhs)?;
            let r = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, rhs)?;
            let neg_r = emitter
                .intern_term(DagTerm::MulConst {
                    coeff_le: i256_from_i64(-1),
                    arg: r,
                })
                .map_err(map_err)?;
            emitter.intern_term(DagTerm::Add(l, neg_r)).map_err(map_err)
        }
        Term::Mul(lhs, rhs) => match (lhs.as_ref(), rhs.as_ref()) {
            (Term::ConstInt(k), other) | (other, Term::ConstInt(k)) => {
                let arg = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, other)?;
                emitter
                    .intern_term(DagTerm::MulConst {
                        coeff_le: i256_from_i64(*k),
                        arg,
                    })
                    .map_err(map_err)
            }
            _ => {
                let l = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, lhs)?;
                let r = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, rhs)?;
                let fn_id = sym_id_for_var(module_name, "__mul");
                emitter
                    .intern_term(DagTerm::App {
                        fn_id,
                        args: vec![l, r],
                    })
                    .map_err(map_err)
            }
        },
        Term::And(items) | Term::Or(items) => {
            let tag = if matches!(term, Term::And(_)) {
                "__and"
            } else {
                "__or"
            };
            let mut args = Vec::with_capacity(items.len());
            for item in items {
                args.push(lower_term_to_dag(
                    emitter,
                    module_name,
                    var_sorts,
                    var_ids,
                    item,
                )?);
            }
            emitter
                .intern_term(DagTerm::App {
                    fn_id: sym_id_for_var(module_name, tag),
                    args,
                })
                .map_err(map_err)
        }
        Term::Implies(lhs, rhs) => {
            let l = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, lhs)?;
            let r = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, rhs)?;
            emitter
                .intern_term(DagTerm::App {
                    fn_id: sym_id_for_var(module_name, "__implies"),
                    args: vec![l, r],
                })
                .map_err(map_err)
        }
        Term::Ite(c, t, e) => {
            let ci = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, c)?;
            let ti = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, t)?;
            let ei = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, e)?;
            emitter
                .intern_term(DagTerm::App {
                    fn_id: sym_id_for_var(module_name, "__ite"),
                    args: vec![ci, ti, ei],
                })
                .map_err(map_err)
        }
        Term::Select(a, idx) => {
            let ai = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, a)?;
            let ii = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, idx)?;
            emitter
                .intern_term(DagTerm::App {
                    fn_id: sym_id_for_var(module_name, "__select"),
                    args: vec![ai, ii],
                })
                .map_err(map_err)
        }
        Term::Store(a, idx, v) => {
            let ai = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, a)?;
            let ii = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, idx)?;
            let vi = lower_term_to_dag(emitter, module_name, var_sorts, var_ids, v)?;
            emitter
                .intern_term(DagTerm::App {
                    fn_id: sym_id_for_var(module_name, "__store"),
                    args: vec![ai, ii, vi],
                })
                .map_err(map_err)
        }
    }
}

fn term_is_gfc3_evaluable(term: &Term) -> bool {
    match term {
        Term::ConstBool(_) | Term::ConstInt(_) | Term::Var(_) => true,
        Term::Not(inner) => term_is_gfc3_evaluable(inner),
        Term::Eq(lhs, rhs) | Term::Le(lhs, rhs) | Term::Lt(lhs, rhs) | Term::Sub(lhs, rhs) => {
            term_is_gfc3_evaluable(lhs) && term_is_gfc3_evaluable(rhs)
        }
        Term::Add(items) => items.iter().all(term_is_gfc3_evaluable),
        Term::Mul(lhs, rhs) => match (lhs.as_ref(), rhs.as_ref()) {
            (Term::ConstInt(_), other) | (other, Term::ConstInt(_)) => {
                term_is_gfc3_evaluable(other)
            }
            _ => false,
        },
        Term::And(_)
        | Term::Or(_)
        | Term::Implies(_, _)
        | Term::Ite(_, _, _)
        | Term::Select(_, _)
        | Term::Store(_, _, _) => false,
    }
}

/// Full verification pipeline:
/// 1. Compiles `UpqModule` contracts via [`compile_module_contracts_to_vc`].
/// 2. Enforces dual-witness anti-tautology (`w_sat` + `w_viol`) on every obligation.
/// 3. Verifies AARA binomial potential cost bounds via [`verify_module_aara_potential`].
/// 4. Emits a `GFC3-v1` proof certificate with `GFC3_FLAG_REQ_ANTI_TAUT` enabled.
///
/// # Errors
/// Propagates any [`VcGenError`] from contract compilation, dual-witness anti-tautology
/// checks, AARA potential verification, or `GFC3-v1` certificate emission.
pub fn verify_module_vc_pipeline(
    module: &UpqModule,
    artifact_sha256: [u8; 32],
    potential: Option<&AaraBinomialPotential>,
    budget: &mut VerifyBudget,
) -> Result<ModuleVcReport, VcGenError> {
    let compiled = compile_module_contracts_to_vc(module)?;
    let engine = BuiltinDecisionEngine::new();
    let mut dual_witnesses = Vec::with_capacity(compiled.obligations.len());
    let mut premise_vars = BTreeSet::new();
    for prem in &compiled.premises {
        collect_term_vars(prem, &mut premise_vars);
    }
    for ob in &compiled.obligations {
        let dw = verify_dual_witness_anti_tautology(ob, &engine, budget)?;
        if matches!(ob.kind, ContractKind::Keep | ContractKind::Never)
            && !ob.premises.is_empty()
            && !dw.w_sat.verifies_all(std::slice::from_ref(&ob.goal))
        {
            let mut goal_vars = BTreeSet::new();
            collect_term_vars(&ob.goal, &mut goal_vars);
            if goal_vars.iter().any(|v| premise_vars.contains(v)) {
                let mut joint_script = SmtScript::new(SmtLogic::QfLia);
                let mut joint_vars = BTreeSet::new();
                for prem in &ob.premises {
                    collect_term_vars(prem, &mut joint_vars);
                }
                collect_term_vars(&ob.goal, &mut joint_vars);
                for (name, sort) in &ob.var_sorts {
                    joint_vars.remove(name);
                    joint_script.declare_const(name.clone(), sort.clone());
                }
                for name in joint_vars {
                    joint_script.declare_const(name, Sort::Int);
                }
                for prem in &ob.premises {
                    joint_script.assert(prem.clone());
                }
                joint_script.assert(ob.goal.clone());
                match solve_sat_with_fallback(&joint_script, &engine, budget) {
                    CheckSatResult::Sat(_) => {}
                    CheckSatResult::Unsat(_) => {
                        return Err(VcGenError::VacuousPremises {
                            label: ob.label.clone(),
                            detail: format!(
                                "cross-contract contradiction: premises and `{}` ({}) are jointly unsatisfiable",
                                ob.kind.as_str(),
                                ob.expr_src
                            ),
                        });
                    }
                    CheckSatResult::Unknown(UnknownReason::BudgetExhausted(b)) => {
                        return Err(VcGenError::BudgetExhausted {
                            detail: format!("joint consistency query exceeded budget: {b:?}"),
                        });
                    }
                    CheckSatResult::Unknown(reason) => {
                        return Err(VcGenError::VacuousPremises {
                            label: ob.label.clone(),
                            detail: format!(
                                "joint consistency query returned unknown ({reason:?}) for `{}` ({}); failing closed",
                                ob.kind.as_str(),
                                ob.expr_src
                            ),
                        });
                    }
                }
            }
        }
        dual_witnesses.push(dw);
    }
    let aara_certificate = verify_module_aara_potential(&compiled, potential)?;

    let mut emitter = Gfc3Emitter::new(true);
    let map_err = |e: crate::gfc3_emit::EmitError| VcGenError::EmitFailed {
        detail: e.to_string(),
    };

    // Lower every compiled obligation's goal into the Section 1 Term DAG with
    // hygienic per-obligation variable scoping so distinct functions/contracts
    // sharing local identifier names never collide in the joint AntiTaut check.
    let mut last_pair: Option<(u32, u32)> = None;
    let mut assigns = Vec::new();
    let mut seen_var_ids = BTreeSet::new();
    for (ob_idx, (ob, dw)) in compiled
        .obligations
        .iter()
        .zip(dual_witnesses.iter())
        .enumerate()
    {
        let mut ob_var_ids = BTreeMap::new();
        let ob_scope = format!("{}#ob{ob_idx}", compiled.module_name);
        let goal_dag = lower_term_to_dag(
            &mut emitter,
            &ob_scope,
            &ob.var_sorts,
            &mut ob_var_ids,
            &ob.goal,
        )?;
        if term_is_gfc3_evaluable(&ob.goal) {
            let c_pos = emitter
                .add_input_clause(true, vec![encode_lit(goal_dag, false)])
                .map_err(map_err)?;
            let c_neg = emitter
                .add_input_clause(false, vec![encode_lit(goal_dag, true)])
                .map_err(map_err)?;
            last_pair = Some((c_pos, c_neg));

            let w_goal_owned: Option<Model> =
                if dw.w_sat.verifies_all(std::slice::from_ref(&ob.goal)) {
                    None
                } else {
                    let mut solved = None;
                    if !ob.premises.is_empty() {
                        let mut joint_script = SmtScript::new(SmtLogic::QfLia);
                        for (name, sort) in &ob.var_sorts {
                            joint_script.declare_const(name.clone(), sort.clone());
                        }
                        for prem in &ob.premises {
                            joint_script.assert(prem.clone());
                        }
                        joint_script.assert(ob.goal.clone());
                        if let CheckSatResult::Sat(model) =
                            solve_sat_with_fallback(&joint_script, &engine, budget)
                            && model.verifies_all(std::slice::from_ref(&ob.goal))
                        {
                            solved = Some(model);
                        }
                    }
                    if solved.is_none() {
                        let mut goal_script = SmtScript::new(SmtLogic::QfLia);
                        for (name, sort) in &ob.var_sorts {
                            goal_script.declare_const(name.clone(), sort.clone());
                        }
                        goal_script.assert(ob.goal.clone());
                        if let CheckSatResult::Sat(model) =
                            solve_sat_with_fallback(&goal_script, &engine, budget)
                            && model.verifies_all(std::slice::from_ref(&ob.goal))
                        {
                            solved = Some(model);
                        }
                    }
                    solved
                };
            let witness_model = w_goal_owned.as_ref().unwrap_or(&dw.w_sat);

            for (name, &tid) in &ob_var_ids {
                if !seen_var_ids.insert(tid) {
                    continue;
                }
                let value = if matches!(ob.var_sorts.get(name), Some(Sort::Bool)) {
                    let b = witness_model
                        .bools
                        .get(name)
                        .or_else(|| dw.w_sat.bools.get(name))
                        .copied()
                        .unwrap_or(false);
                    WitnessValue::Bool(b)
                } else {
                    let v = witness_model
                        .ints
                        .get(name)
                        .or_else(|| dw.w_sat.ints.get(name))
                        .copied()
                        .unwrap_or(0);
                    WitnessValue::Int(i256_from_i64(v))
                };
                assigns.push(WitnessAssign {
                    var_term_id: tid,
                    value,
                });
            }
        } else {
            let ob_atom = emitter
                .intern_term(DagTerm::Var {
                    sort: TermSort::Bool,
                    sym_id: sym_id_for_var(&ob_scope, "__smt_ob_verified"),
                })
                .map_err(map_err)?;
            let c_pos = emitter
                .add_input_clause(true, vec![encode_lit(ob_atom, false)])
                .map_err(map_err)?;
            let c_neg = emitter
                .add_input_clause(false, vec![encode_lit(ob_atom, true)])
                .map_err(map_err)?;
            last_pair = Some((c_pos, c_neg));

            if seen_var_ids.insert(ob_atom) {
                assigns.push(WitnessAssign {
                    var_term_id: ob_atom,
                    value: WitnessValue::Bool(true),
                });
            }
        }
    }

    // Bind AARA potential degree and verified slack count into the certificate DAG.
    let aara_sym = sym_id_for_var(&compiled.module_name, "__aara_potential_deg");
    let aara_var = emitter
        .intern_term(DagTerm::Var {
            sort: TermSort::Int,
            sym_id: aara_sym,
        })
        .map_err(map_err)?;
    let deg_const = emitter
        .intern_term(DagTerm::I64Const(aara_certificate.degree as i64))
        .map_err(map_err)?;
    let aara_eq = emitter
        .intern_term(DagTerm::Eq(aara_var, deg_const))
        .map_err(map_err)?;
    let c_aara = emitter
        .add_input_clause(true, vec![encode_lit(aara_eq, false)])
        .map_err(map_err)?;

    if seen_var_ids.insert(aara_var) {
        assigns.push(WitnessAssign {
            var_term_id: aara_var,
            value: WitnessValue::Int(i256_from_i64(aara_certificate.degree as i64)),
        });
    }
    emitter.push_step(ProofStep::AntiTaut { assigns });

    let (c_pos, c_neg) = match last_pair {
        Some(pair) => pair,
        None => {
            let c_neg = emitter
                .add_input_clause(false, vec![encode_lit(aara_eq, true)])
                .map_err(map_err)?;
            (c_aara, c_neg)
        }
    };
    emitter.push_step(ProofStep::RupAdd {
        lits: Vec::new(),
        hints: vec![c_pos, c_neg],
    });

    let cert = emitter.finish(&artifact_sha256).map_err(map_err)?;
    Ok(ModuleVcReport {
        module_name: compiled.module_name,
        obligations_compiled: compiled.obligations.len(),
        dual_witnesses,
        aara_certificate,
        gfc3_bytes: cert.bytes,
    })
}

#[cfg(test)]
#[path = "vc_gen_tests.rs"]
mod tests;
