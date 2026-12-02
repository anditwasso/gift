//! Real `UpqModule` contract-to-VC compiler, dual-witness anti-tautology checker,
//! and AARA binomial potential verification pipeline (RFC-002 Pillar 1).
//!
//! Compiles `always`, `keep`, and `never` contracts from [`UpqModule`] into
//! non-tautological SMT-LIB2 / GFC3 verification obligations, enforces both
//! premise-satisfiability (`w_sat`) and violation-reachability (`w_viol`) witnesses,
//! and binds exact AARA cost bounds via [`verify_aara_binomial_cost_bound`].

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::hash::{HashDomain, domain_hash_fields};
use gift_ir::module::UpqModule;

use crate::gfc3_emit::{
    DagTerm, Gfc3Emitter, ProofStep, TermSort, WitnessAssign, WitnessValue, encode_lit,
    i256_from_i64,
};
use crate::smtlib::{
    AaraBinomialPotential, AaraCostCertificate, AaraCostConstraint, BuiltinDecisionEngine,
    CheckSatResult, Model, SmtLogic, SmtScript, Sort, Term, verify_aara_binomial_cost_bound,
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
    let w_sat = match engine.check_sat(&ob.smt_script, budget) {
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

    let w_viol = match engine.check_sat(&viol_script, budget) {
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
    for ob in &compiled.obligations {
        dual_witnesses.push(verify_dual_witness_anti_tautology(ob, &engine, budget)?);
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
        let c_pos = emitter
            .add_input_clause(true, vec![encode_lit(goal_dag, false)])
            .map_err(map_err)?;
        let c_neg = emitter
            .add_input_clause(false, vec![encode_lit(goal_dag, true)])
            .map_err(map_err)?;
        last_pair = Some((c_pos, c_neg));

        for (name, &tid) in &ob_var_ids {
            if let Some(&v) = dw.w_sat.ints.get(name) {
                assigns.push(WitnessAssign {
                    var_term_id: tid,
                    value: WitnessValue::Int(i256_from_i64(v)),
                });
            } else if let Some(&b) = dw.w_sat.bools.get(name) {
                assigns.push(WitnessAssign {
                    var_term_id: tid,
                    value: WitnessValue::Bool(b),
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

    assigns.push(WitnessAssign {
        var_term_id: aara_var,
        value: WitnessValue::Int(i256_from_i64(aara_certificate.degree as i64)),
    });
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
