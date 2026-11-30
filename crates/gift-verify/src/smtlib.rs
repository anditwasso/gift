#![allow(clippy::should_implement_trait, dead_code)]
//! Typed SMT-LIB2 v2.6 AST, deterministic script emitter, and sound built-in
//! Tier 1 decision procedure (`BuiltinDecisionEngine`).
//!
//! Strictly `#![forbid(unsafe_code)]` with zero external crate dependencies.
//! All iteration orders use `BTreeMap`/`BTreeSet` and deterministic `VerifyBudget`
//! accounting (`op_count` only, zero wall-clock timers).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::{UnknownReason, VerifyBudget};

/// SMT-LIB2 v2.6 logic identifier supported by `gift-verify`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SmtLogic {
    /// Quantifier-free linear integer arithmetic.
    QfLia,
    /// Quantifier-free fixed-size bitvectors.
    QfBv,
    /// Quantifier-free arrays, uninterpreted functions, and linear integer arithmetic.
    QfAuflia,
}

impl SmtLogic {
    /// Canonical SMT-LIB2 logic symbol.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::QfLia => "QF_LIA",
            Self::QfBv => "QF_BV",
            Self::QfAuflia => "QF_AUFLIA",
        }
    }
}

/// Typed SMT-LIB2 v2.6 sort.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sort {
    /// Boolean sort (`Bool`).
    Bool,
    /// Unbounded mathematical integer sort (`Int`).
    Int,
    /// Fixed-width bitvector sort (`(_ BitVec width)`).
    BitVec(u32),
    /// Functional array sort (`(Array index element)`).
    Array(Box<Sort>, Box<Sort>),
    /// Algebraic data type sort reference by name.
    Adt(String),
}

impl Sort {
    /// Formats the sort as an SMT-LIB2 v2.6 S-expression.
    #[must_use]
    pub fn to_smt2(&self) -> String {
        match self {
            Self::Bool => String::from("Bool"),
            Self::Int => String::from("Int"),
            Self::BitVec(width) => format!("(_ BitVec {width})"),
            Self::Array(index, elem) => {
                format!("(Array {} {})", index.to_smt2(), elem.to_smt2())
            }
            Self::Adt(name) => format_symbol(name),
        }
    }
}

/// Named field inside an algebraic datatype constructor.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdtField {
    pub name: String,
    pub sort: Sort,
}

/// Constructor inside an algebraic datatype declaration.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdtConstructor {
    pub name: String,
    pub fields: Vec<AdtField>,
}

/// Algebraic datatype declaration emitted via `(declare-datatype ...)`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdtDecl {
    pub name: String,
    pub constructors: Vec<AdtConstructor>,
}

/// Typed SMT-LIB2 v2.6 term AST.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Term {
    ConstBool(bool),
    ConstInt(i64),
    Var(String),
    Not(Box<Term>),
    And(Vec<Term>),
    Or(Vec<Term>),
    Implies(Box<Term>, Box<Term>),
    Eq(Box<Term>, Box<Term>),
    Lt(Box<Term>, Box<Term>),
    Le(Box<Term>, Box<Term>),
    Add(Vec<Term>),
    Sub(Box<Term>, Box<Term>),
    Mul(Box<Term>, Box<Term>),
    Ite(Box<Term>, Box<Term>, Box<Term>),
    Select(Box<Term>, Box<Term>),
    Store(Box<Term>, Box<Term>, Box<Term>),
}

impl Term {
    /// Boolean constant term.
    #[must_use]
    pub const fn bool_val(value: bool) -> Self {
        Self::ConstBool(value)
    }

    /// Integer constant term.
    #[must_use]
    pub const fn int_val(value: i64) -> Self {
        Self::ConstInt(value)
    }

    /// Named variable reference.
    #[must_use]
    pub fn var(name: impl Into<String>) -> Self {
        Self::Var(name.into())
    }

    /// Logical negation.
    #[must_use]
    pub fn not(inner: Self) -> Self {
        Self::Not(Box::new(inner))
    }

    /// Logical conjunction.
    #[must_use]
    pub fn and(terms: Vec<Self>) -> Self {
        Self::And(terms)
    }

    /// Logical disjunction.
    #[must_use]
    pub fn or(terms: Vec<Self>) -> Self {
        Self::Or(terms)
    }

    /// Logical implication (`lhs => rhs`).
    #[must_use]
    pub fn implies(lhs: Self, rhs: Self) -> Self {
        Self::Implies(Box::new(lhs), Box::new(rhs))
    }

    /// Equality (`lhs = rhs`).
    #[must_use]
    pub fn eq(lhs: Self, rhs: Self) -> Self {
        Self::Eq(Box::new(lhs), Box::new(rhs))
    }

    /// Disequality (`not (= lhs rhs)`).
    #[must_use]
    pub fn neq(lhs: Self, rhs: Self) -> Self {
        Self::not(Self::eq(lhs, rhs))
    }

    /// Strict less-than (`lhs < rhs`).
    #[must_use]
    pub fn lt(lhs: Self, rhs: Self) -> Self {
        Self::Lt(Box::new(lhs), Box::new(rhs))
    }

    /// Less-than-or-equal (`lhs <= rhs`).
    #[must_use]
    pub fn le(lhs: Self, rhs: Self) -> Self {
        Self::Le(Box::new(lhs), Box::new(rhs))
    }

    /// Strict greater-than (`rhs < lhs`).
    #[must_use]
    pub fn gt(lhs: Self, rhs: Self) -> Self {
        Self::lt(rhs, lhs)
    }

    /// Greater-than-or-equal (`rhs <= lhs`).
    #[must_use]
    pub fn ge(lhs: Self, rhs: Self) -> Self {
        Self::le(rhs, lhs)
    }

    /// Addition.
    #[must_use]
    pub fn add(terms: Vec<Self>) -> Self {
        Self::Add(terms)
    }

    /// Subtraction (`lhs - rhs`).
    #[must_use]
    pub fn sub(lhs: Self, rhs: Self) -> Self {
        Self::Sub(Box::new(lhs), Box::new(rhs))
    }

    /// Multiplication (`lhs * rhs`).
    #[must_use]
    pub fn mul(lhs: Self, rhs: Self) -> Self {
        Self::Mul(Box::new(lhs), Box::new(rhs))
    }

    /// Conditional expression (`ite cond then_branch else_branch`).
    #[must_use]
    pub fn ite(cond: Self, then_branch: Self, else_branch: Self) -> Self {
        Self::Ite(Box::new(cond), Box::new(then_branch), Box::new(else_branch))
    }

    /// Array read (`select array index`).
    #[must_use]
    pub fn select(array: Self, index: Self) -> Self {
        Self::Select(Box::new(array), Box::new(index))
    }

    /// Array functional update (`store array index value`).
    #[must_use]
    pub fn store(array: Self, index: Self, value: Self) -> Self {
        Self::Store(Box::new(array), Box::new(index), Box::new(value))
    }

    /// Formats the term as a deterministic SMT-LIB2 v2.6 S-expression.
    #[must_use]
    pub fn to_smt2(&self) -> String {
        let mut out = String::new();
        self.write_smt2(&mut out);
        out
    }

    fn write_smt2(&self, out: &mut String) {
        match self {
            Self::ConstBool(true) => out.push_str("true"),
            Self::ConstBool(false) => out.push_str("false"),
            Self::ConstInt(value) => {
                let wide = i128::from(*value);
                if wide < 0 {
                    let _ = write!(out, "(- {})", -wide);
                } else {
                    let _ = write!(out, "{wide}");
                }
            }
            Self::Var(name) => out.push_str(&format_symbol(name)),
            Self::Not(inner) => {
                out.push_str("(not ");
                inner.write_smt2(out);
                out.push(')');
            }
            Self::And(terms) => match terms.as_slice() {
                [] => out.push_str("true"),
                [single] => single.write_smt2(out),
                many => {
                    out.push_str("(and");
                    for term in many {
                        out.push(' ');
                        term.write_smt2(out);
                    }
                    out.push(')');
                }
            },
            Self::Or(terms) => match terms.as_slice() {
                [] => out.push_str("false"),
                [single] => single.write_smt2(out),
                many => {
                    out.push_str("(or");
                    for term in many {
                        out.push(' ');
                        term.write_smt2(out);
                    }
                    out.push(')');
                }
            },
            Self::Implies(lhs, rhs) => {
                out.push_str("(=> ");
                lhs.write_smt2(out);
                out.push(' ');
                rhs.write_smt2(out);
                out.push(')');
            }
            Self::Eq(lhs, rhs) => {
                out.push_str("(= ");
                lhs.write_smt2(out);
                out.push(' ');
                rhs.write_smt2(out);
                out.push(')');
            }
            Self::Lt(lhs, rhs) => {
                out.push_str("(< ");
                lhs.write_smt2(out);
                out.push(' ');
                rhs.write_smt2(out);
                out.push(')');
            }
            Self::Le(lhs, rhs) => {
                out.push_str("(<= ");
                lhs.write_smt2(out);
                out.push(' ');
                rhs.write_smt2(out);
                out.push(')');
            }
            Self::Add(terms) => match terms.as_slice() {
                [] => out.push('0'),
                [single] => single.write_smt2(out),
                many => {
                    out.push_str("(+");
                    for term in many {
                        out.push(' ');
                        term.write_smt2(out);
                    }
                    out.push(')');
                }
            },
            Self::Sub(lhs, rhs) => {
                out.push_str("(- ");
                lhs.write_smt2(out);
                out.push(' ');
                rhs.write_smt2(out);
                out.push(')');
            }
            Self::Mul(lhs, rhs) => {
                out.push_str("(* ");
                lhs.write_smt2(out);
                out.push(' ');
                rhs.write_smt2(out);
                out.push(')');
            }
            Self::Ite(cond, then_branch, else_branch) => {
                out.push_str("(ite ");
                cond.write_smt2(out);
                out.push(' ');
                then_branch.write_smt2(out);
                out.push(' ');
                else_branch.write_smt2(out);
                out.push(')');
            }
            Self::Select(array, index) => {
                out.push_str("(select ");
                array.write_smt2(out);
                out.push(' ');
                index.write_smt2(out);
                out.push(')');
            }
            Self::Store(array, index, value) => {
                out.push_str("(store ");
                array.write_smt2(out);
                out.push(' ');
                index.write_smt2(out);
                out.push(' ');
                value.write_smt2(out);
                out.push(')');
            }
        }
    }
}

/// Complete, deterministic SMT-LIB2 v2.6 verification script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtScript {
    pub logic: SmtLogic,
    pub produce_proofs: bool,
    pub produce_models: bool,
    pub adts: Vec<AdtDecl>,
    pub decls: BTreeMap<String, Sort>,
    pub assertions: Vec<Term>,
}

impl SmtScript {
    /// Creates an empty script for `logic` with proof and model production enabled.
    #[must_use]
    pub fn new(logic: SmtLogic) -> Self {
        Self {
            logic,
            produce_proofs: true,
            produce_models: true,
            adts: Vec::new(),
            decls: BTreeMap::new(),
            assertions: Vec::new(),
        }
    }

    /// Declares a typed constant (0-ary symbol).
    pub fn declare_const(&mut self, name: impl Into<String>, sort: Sort) -> &mut Self {
        self.decls.insert(name.into(), sort);
        self
    }

    /// Declares an algebraic datatype.
    pub fn declare_adt(&mut self, decl: AdtDecl) -> &mut Self {
        self.adts.push(decl);
        self
    }

    /// Appends a boolean assertion to the script.
    pub fn assert(&mut self, term: Term) -> &mut Self {
        self.assertions.push(term);
        self
    }

    /// Returns a cloned script with the negation of `conjecture` asserted for validity checking.
    #[must_use]
    pub fn with_negated_conjecture(&self, conjecture: &Term) -> Self {
        let mut cloned = self.clone();
        cloned.assertions.push(Term::not(conjecture.clone()));
        cloned
    }

    /// Emits a deterministic SMT-LIB2 v2.6 script string.
    #[must_use]
    pub fn emit_smt2(&self) -> String {
        emit_smt2(self)
    }
}

/// Deterministic SMT-LIB2 v2.6 script printer.
///
/// Always emits `(set-option :produce-proofs true)` when enabled, followed by
/// `(set-logic ...)`, sorted declarations, assertions, and `(check-sat)`.
#[must_use]
pub fn emit_smt2(script: &SmtScript) -> String {
    let mut out = String::new();
    if script.produce_proofs {
        out.push_str("(set-option :produce-proofs true)\n");
    }
    if script.produce_models {
        out.push_str("(set-option :produce-models true)\n");
    }
    let _ = writeln!(out, "(set-logic {})", script.logic.as_str());

    for adt in &script.adts {
        let _ = write!(out, "(declare-datatype {} (", format_symbol(&adt.name));
        for (idx, ctor) in adt.constructors.iter().enumerate() {
            if idx > 0 {
                out.push(' ');
            }
            let _ = write!(out, "({}", format_symbol(&ctor.name));
            for field in &ctor.fields {
                let _ = write!(
                    out,
                    " ({} {})",
                    format_symbol(&field.name),
                    field.sort.to_smt2()
                );
            }
            out.push(')');
        }
        out.push_str("))\n");
    }

    for (name, sort) in &script.decls {
        let _ = writeln!(
            out,
            "(declare-const {} {})",
            format_symbol(name),
            sort.to_smt2()
        );
    }

    for assertion in &script.assertions {
        let _ = writeln!(out, "(assert {})", assertion.to_smt2());
    }

    out.push_str("(check-sat)\n");
    out
}

fn format_symbol(name: &str) -> String {
    let is_simple = !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'~' | b'!'
                        | b'@'
                        | b'$'
                        | b'%'
                        | b'^'
                        | b'&'
                        | b'*'
                        | b'_'
                        | b'-'
                        | b'+'
                        | b'='
                        | b'<'
                        | b'>'
                        | b'.'
                        | b'?'
                        | b'/'
                )
        });
    if is_simple {
        name.to_owned()
    } else {
        let sanitized = name.replace(['|', '\\'], "_");
        format!("|{sanitized}|")
    }
}

/// Evaluated ground value used for concrete model verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EvalValue {
    Bool(bool),
    Int(i128),
}

/// Concrete satisfying assignment produced by a solver.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    pub bools: BTreeMap<String, bool>,
    pub ints: BTreeMap<String, i64>,
}

impl Model {
    /// Deterministic single-line summary of the model (e.g., `x = 1, y = 2`).
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts = Vec::with_capacity(self.bools.len() + self.ints.len());
        for (name, val) in &self.bools {
            parts.push(format!("{name} = {val}"));
        }
        for (name, val) in &self.ints {
            parts.push(format!("{name} = {val}"));
        }
        if parts.is_empty() {
            String::from("(empty model)")
        } else {
            parts.join(", ")
        }
    }

    /// Evaluates `term` under this concrete assignment, returning `None` if an
    /// uninterpreted or unsupported construct cannot be concretely evaluated.
    #[must_use]
    pub fn eval_term(&self, term: &Term) -> Option<EvalValue> {
        match term {
            Term::ConstBool(b) => Some(EvalValue::Bool(*b)),
            Term::ConstInt(n) => Some(EvalValue::Int(i128::from(*n))),
            Term::Var(name) => {
                if let Some(&b) = self.bools.get(name) {
                    Some(EvalValue::Bool(b))
                } else {
                    self.ints.get(name).map(|&n| EvalValue::Int(i128::from(n)))
                }
            }
            Term::Not(inner) => match self.eval_term(inner)? {
                EvalValue::Bool(b) => Some(EvalValue::Bool(!b)),
                EvalValue::Int(_) => None,
            },
            Term::And(terms) => {
                for t in terms {
                    match self.eval_term(t)? {
                        EvalValue::Bool(false) => return Some(EvalValue::Bool(false)),
                        EvalValue::Bool(true) => {}
                        EvalValue::Int(_) => return None,
                    }
                }
                Some(EvalValue::Bool(true))
            }
            Term::Or(terms) => {
                for t in terms {
                    match self.eval_term(t)? {
                        EvalValue::Bool(true) => return Some(EvalValue::Bool(true)),
                        EvalValue::Bool(false) => {}
                        EvalValue::Int(_) => return None,
                    }
                }
                Some(EvalValue::Bool(false))
            }
            Term::Implies(lhs, rhs) => match self.eval_term(lhs)? {
                EvalValue::Bool(false) => Some(EvalValue::Bool(true)),
                EvalValue::Bool(true) => match self.eval_term(rhs)? {
                    EvalValue::Bool(r) => Some(EvalValue::Bool(r)),
                    EvalValue::Int(_) => None,
                },
                EvalValue::Int(_) => None,
            },
            Term::Eq(lhs, rhs) => {
                let l = self.eval_term(lhs)?;
                let r = self.eval_term(rhs)?;
                match (l, r) {
                    (EvalValue::Bool(a), EvalValue::Bool(b)) => Some(EvalValue::Bool(a == b)),
                    (EvalValue::Int(a), EvalValue::Int(b)) => Some(EvalValue::Bool(a == b)),
                    _ => None,
                }
            }
            Term::Lt(lhs, rhs) => match (self.eval_term(lhs)?, self.eval_term(rhs)?) {
                (EvalValue::Int(a), EvalValue::Int(b)) => Some(EvalValue::Bool(a < b)),
                _ => None,
            },
            Term::Le(lhs, rhs) => match (self.eval_term(lhs)?, self.eval_term(rhs)?) {
                (EvalValue::Int(a), EvalValue::Int(b)) => Some(EvalValue::Bool(a <= b)),
                _ => None,
            },
            Term::Add(terms) => {
                let mut acc = 0i128;
                for t in terms {
                    match self.eval_term(t)? {
                        EvalValue::Int(v) => acc = acc.checked_add(v)?,
                        EvalValue::Bool(_) => return None,
                    }
                }
                Some(EvalValue::Int(acc))
            }
            Term::Sub(lhs, rhs) => match (self.eval_term(lhs)?, self.eval_term(rhs)?) {
                (EvalValue::Int(a), EvalValue::Int(b)) => Some(EvalValue::Int(a.checked_sub(b)?)),
                _ => None,
            },
            Term::Mul(lhs, rhs) => match (self.eval_term(lhs)?, self.eval_term(rhs)?) {
                (EvalValue::Int(a), EvalValue::Int(b)) => Some(EvalValue::Int(a.checked_mul(b)?)),
                _ => None,
            },
            Term::Ite(cond, then_branch, else_branch) => match self.eval_term(cond)? {
                EvalValue::Bool(true) => self.eval_term(then_branch),
                EvalValue::Bool(false) => self.eval_term(else_branch),
                EvalValue::Int(_) => None,
            },
            Term::Select(_, _) | Term::Store(_, _, _) => None,
        }
    }

    /// Verifies that every assertion in `assertions` evaluates to `true` under this model.
    #[must_use]
    pub fn verifies_all(&self, assertions: &[Term]) -> bool {
        assertions
            .iter()
            .all(|term| self.eval_term(term) == Some(EvalValue::Bool(true)))
    }
}

/// Individual deduction step recorded in a [`ProofTrace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofStep {
    /// Propositional clause became falsified under the current partial assignment.
    PropositionalConflict { clause_index: usize },
    /// Literal forced by unit propagation.
    UnitPropagation { atom: String, value: bool },
    /// Case split on an unassigned boolean or theory atom.
    CaseSplit { atom: String, value: bool },
    /// Equality/congruence closure derived a contradiction (`a = b` vs `a != b` or distinct constants).
    CongruenceConflict { detail: String },
    /// Difference-logic negative cycle witnessing integer arithmetic unsatisfiability.
    DiffNegativeCycle { cycle_weight: i128, edge_count: usize },
    /// Linear interval bound contradiction (`min(lhs) > 0` for `lhs <= 0`).
    IntervalConflict { min_value: i128 },
    /// Direct constant contradiction (e.g. `1 <= 0` or `false`).
    ConstantConflict { detail: String },
}

/// Structured unsatisfiability proof trace produced by [`BuiltinDecisionEngine`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProofTrace {
    pub steps: Vec<ProofStep>,
    pub branches_closed: usize,
}

/// Result of a satisfiability check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckSatResult {
    /// Formula is satisfiable with a concrete, evaluated [`Model`].
    Sat(Model),
    /// Formula is unsatisfiable with a recorded [`ProofTrace`].
    Unsat(ProofTrace),
    /// Solver could not decide within the deterministic budget or supported theory fragment.
    Unknown(UnknownReason),
}

/// Built-in, sound, deterministic Tier 1 decision procedure for:
/// - Propositional logic (Tseitin CNF + DPLL with unit propagation)
/// - Equality and uninterpreted function / array congruence closure (Union-Find)
/// - Quantifier-free integer difference logic (`QF_IDL`) + linear interval bounds
///
/// Soundness invariants:
/// - Never returns [`CheckSatResult::Sat`] unless the concrete [`Model`] evaluates
///   every original assertion to `true`.
/// - Never returns [`CheckSatResult::Unsat`] unless every branch of the search tree
///   is closed by a sound contradiction without encountering an incomplete fragment.
#[derive(Debug, Clone, Default)]
pub struct BuiltinDecisionEngine {
    max_ite_lift_depth: usize,
    max_split_lemmas: usize,
}

impl BuiltinDecisionEngine {
    /// Creates a built-in decision engine with default deterministic limits.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            max_ite_lift_depth: 8,
            max_split_lemmas: 64,
        }
    }

    /// Checks satisfiability of `script.assertions` under `budget`.
    pub fn check_sat(&self, script: &SmtScript, budget: &mut VerifyBudget) -> CheckSatResult {
        if script.assertions.is_empty() {
            let model = default_model_for_decls(&script.decls);
            return CheckSatResult::Sat(model);
        }

        let mut cnf = CnfBuilder::new(&script.decls, self.max_ite_lift_depth);
        for assertion in &script.assertions {
            if let Err(reason) = cnf.assert_term(assertion, budget) {
                return CheckSatResult::Unknown(reason);
            }
        }

        if cnf.trivially_unsat {
            return CheckSatResult::Unsat(ProofTrace {
                steps: vec![ProofStep::ConstantConflict {
                    detail: String::from("assertion simplified to false"),
                }],
                branches_closed: 1,
            });
        }

        let mut solver = DpllTSolver::new(
            cnf,
            &script.decls,
            &script.assertions,
            self.max_split_lemmas,
        );
        solver.solve(budget)
    }

    /// Checks validity of `conjecture` under the assumptions in `script` by
    /// checking satisfiability of `script.assertions /\ not(conjecture)`.
    pub fn check_valid(
        &self,
        script: &SmtScript,
        conjecture: &Term,
        budget: &mut VerifyBudget,
    ) -> CheckSatResult {
        let negated = script.with_negated_conjecture(conjecture);
        self.check_sat(&negated, budget)
    }
}

fn default_model_for_decls(decls: &BTreeMap<String, Sort>) -> Model {
    let mut model = Model::default();
    for (name, sort) in decls {
        match sort {
            Sort::Bool => {
                model.bools.insert(name.clone(), false);
            }
            Sort::Int => {
                model.ints.insert(name.clone(), 0);
            }
            Sort::BitVec(_) | Sort::Array(_, _) | Sort::Adt(_) => {}
        }
    }
    model
}

// ---------------------------------------------------------------------------
// Internal CNF / Tseitin encoding
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Atom {
    BoolVar(String),
    Eq(Term, Term),
    Lt(Term, Term),
    Le(Term, Term),
    Tseitin(usize),
    Opaque(Term),
}

impl Atom {
    fn label(&self) -> String {
        match self {
            Self::BoolVar(name) => name.clone(),
            Self::Eq(a, b) => format!("(= {} {})", a.to_smt2(), b.to_smt2()),
            Self::Lt(a, b) => format!("(< {} {})", a.to_smt2(), b.to_smt2()),
            Self::Le(a, b) => format!("(<= {} {})", a.to_smt2(), b.to_smt2()),
            Self::Tseitin(id) => format!("__t{id}"),
            Self::Opaque(t) => t.to_smt2(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Literal {
    atom: usize,
    negated: bool,
}

impl Literal {
    const fn pos(atom: usize) -> Self {
        Self {
            atom,
            negated: false,
        }
    }

    const fn neg(atom: usize) -> Self {
        Self {
            atom,
            negated: true,
        }
    }

    const fn invert(self) -> Self {
        Self {
            atom: self.atom,
            negated: !self.negated,
        }
    }
}

struct CnfBuilder<'a> {
    decls: &'a BTreeMap<String, Sort>,
    atoms: Vec<Atom>,
    atom_index: BTreeMap<Atom, usize>,
    clauses: Vec<Vec<Literal>>,
    next_tseitin: usize,
    trivially_unsat: bool,
    max_ite_lift_depth: usize,
}

impl<'a> CnfBuilder<'a> {
    fn new(decls: &'a BTreeMap<String, Sort>, max_ite_lift_depth: usize) -> Self {
        Self {
            decls,
            atoms: Vec::new(),
            atom_index: BTreeMap::new(),
            clauses: Vec::new(),
            next_tseitin: 0,
            trivially_unsat: false,
            max_ite_lift_depth,
        }
    }

    fn intern_atom(&mut self, atom: Atom) -> usize {
        if let Some(&id) = self.atom_index.get(&atom) {
            id
        } else {
            let id = self.atoms.len();
            self.atoms.push(atom.clone());
            self.atom_index.insert(atom, id);
            id
        }
    }

    fn fresh_tseitin(&mut self) -> Literal {
        let id = self.next_tseitin;
        self.next_tseitin += 1;
        let atom_id = self.intern_atom(Atom::Tseitin(id));
        Literal::pos(atom_id)
    }

    fn is_bool_term(&self, term: &Term) -> bool {
        match term {
            Term::ConstBool(_)
            | Term::Not(_)
            | Term::And(_)
            | Term::Or(_)
            | Term::Implies(_, _)
            | Term::Eq(_, _)
            | Term::Lt(_, _)
            | Term::Le(_, _) => true,
            Term::Var(name) => matches!(self.decls.get(name), Some(Sort::Bool)),
            Term::Ite(_, then_b, else_b) => {
                self.is_bool_term(then_b) || self.is_bool_term(else_b)
            }
            Term::ConstInt(_)
            | Term::Add(_)
            | Term::Sub(_, _)
            | Term::Mul(_, _)
            | Term::Select(_, _)
            | Term::Store(_, _, _) => false,
        }
    }

    fn assert_term(
        &mut self,
        term: &Term,
        budget: &mut VerifyBudget,
    ) -> Result<(), UnknownReason> {
        budget
            .charge_ops(1)
            .map_err(UnknownReason::BudgetExhausted)?;

        let lifted = lift_ite_in_bool(term, self.max_ite_lift_depth)?;
        match lifted {
            Term::ConstBool(true) => Ok(()),
            Term::ConstBool(false) => {
                self.trivially_unsat = true;
                Ok(())
            }
            Term::And(items) => {
                for item in &items {
                    self.assert_term(item, budget)?;
                }
                Ok(())
            }
            other => {
                if let Some(lit) = self.encode_bool(&other, budget)? {
                    self.clauses.push(vec![lit]);
                }
                Ok(())
            }
        }
    }

    /// Encodes a boolean formula into CNF, returning `Some(lit)` representing the formula,
    /// or `None` if it simplified to constant `true`. Sets `trivially_unsat` on top-level
    /// false only when caller asserts it; for subformulas returns a forced-false literal.
    fn encode_bool(
        &mut self,
        term: &Term,
        budget: &mut VerifyBudget,
    ) -> Result<Option<Literal>, UnknownReason> {
        budget
            .charge_ops(1)
            .map_err(UnknownReason::BudgetExhausted)?;

        match term {
            Term::ConstBool(true) => Ok(None),
            Term::ConstBool(false) => {
                let lit = self.fresh_tseitin();
                self.clauses.push(vec![lit.invert()]);
                Ok(Some(lit))
            }
            Term::Var(name) => {
                let id = self.intern_atom(Atom::BoolVar(name.clone()));
                Ok(Some(Literal::pos(id)))
            }
            Term::Not(inner) => match self.encode_bool(inner, budget)? {
                None => {
                    let lit = self.fresh_tseitin();
                    self.clauses.push(vec![lit.invert()]);
                    Ok(Some(lit))
                }
                Some(lit) => Ok(Some(lit.invert())),
            },
            Term::Implies(lhs, rhs) => {
                let equiv = Term::or(vec![Term::not((**lhs).clone()), (**rhs).clone()]);
                self.encode_bool(&equiv, budget)
            }
            Term::And(items) => {
                let mut lits = Vec::with_capacity(items.len());
                for item in items {
                    if let Some(lit) = self.encode_bool(item, budget)? {
                        lits.push(lit);
                    }
                }
                match lits.as_slice() {
                    [] => Ok(None),
                    [single] => Ok(Some(*single)),
                    many => {
                        let gate = self.fresh_tseitin();
                        // gate => l_i  <=>  (!gate \/ l_i)
                        for &lit in many {
                            self.clauses.push(vec![gate.invert(), lit]);
                        }
                        // (/\ l_i) => gate  <=>  (gate \/ !l_1 \/ ... \/ !l_k)
                        let mut back = Vec::with_capacity(many.len() + 1);
                        back.push(gate);
                        for &lit in many {
                            back.push(lit.invert());
                        }
                        self.clauses.push(back);
                        Ok(Some(gate))
                    }
                }
            }
            Term::Or(items) => {
                let mut lits = Vec::with_capacity(items.len());
                for item in items {
                    match self.encode_bool(item, budget)? {
                        None => return Ok(None), // disjunction with `true` is `true`
                        Some(lit) => lits.push(lit),
                    }
                }
                match lits.as_slice() {
                    [] => {
                        let lit = self.fresh_tseitin();
                        self.clauses.push(vec![lit.invert()]);
                        Ok(Some(lit))
                    }
                    [single] => Ok(Some(*single)),
                    many => {
                        let gate = self.fresh_tseitin();
                        // l_i => gate  <=>  (!l_i \/ gate)
                        for &lit in many {
                            self.clauses.push(vec![lit.invert(), gate]);
                        }
                        // gate => (\/ l_i)  <=>  (!gate \/ l_1 \/ ... \/ l_k)
                        let mut fwd = Vec::with_capacity(many.len() + 1);
                        fwd.push(gate.invert());
                        fwd.extend_from_slice(many);
                        self.clauses.push(fwd);
                        Ok(Some(gate))
                    }
                }
            }
            Term::Ite(cond, then_b, else_b) => {
                let equiv = Term::and(vec![
                    Term::implies((**cond).clone(), (**then_b).clone()),
                    Term::implies(Term::not((**cond).clone()), (**else_b).clone()),
                ]);
                self.encode_bool(&equiv, budget)
            }
            Term::Eq(lhs, rhs) => {
                if self.is_bool_term(lhs) || self.is_bool_term(rhs) {
                    let equiv = Term::and(vec![
                        Term::implies((**lhs).clone(), (**rhs).clone()),
                        Term::implies((**rhs).clone(), (**lhs).clone()),
                    ]);
                    self.encode_bool(&equiv, budget)
                } else {
                    let id = self.intern_atom(Atom::Eq((**lhs).clone(), (**rhs).clone()));
                    Ok(Some(Literal::pos(id)))
                }
            }
            Term::Lt(lhs, rhs) => {
                let id = self.intern_atom(Atom::Lt((**lhs).clone(), (**rhs).clone()));
                Ok(Some(Literal::pos(id)))
            }
            Term::Le(lhs, rhs) => {
                let id = self.intern_atom(Atom::Le((**lhs).clone(), (**rhs).clone()));
                Ok(Some(Literal::pos(id)))
            }
            other => {
                let id = self.intern_atom(Atom::Opaque(other.clone()));
                Ok(Some(Literal::pos(id)))
            }
        }
    }
}

/// Lifts non-boolean `Ite` subterms out of atomic comparisons (`Eq`, `Lt`, `Le`).
fn lift_ite_in_bool(term: &Term, depth: usize) -> Result<Term, UnknownReason> {
    match term {
        Term::Not(inner) => Ok(Term::not(lift_ite_in_bool(inner, depth)?)),
        Term::And(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(lift_ite_in_bool(item, depth)?);
            }
            Ok(Term::And(out))
        }
        Term::Or(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(lift_ite_in_bool(item, depth)?);
            }
            Ok(Term::Or(out))
        }
        Term::Implies(lhs, rhs) => Ok(Term::implies(
            lift_ite_in_bool(lhs, depth)?,
            lift_ite_in_bool(rhs, depth)?,
        )),
        Term::Ite(c, t, e) => Ok(Term::ite(
            lift_ite_in_bool(c, depth)?,
            lift_ite_in_bool(t, depth)?,
            lift_ite_in_bool(e, depth)?,
        )),
        Term::Eq(lhs, rhs) => lift_ite_in_binary_pred(lhs, rhs, Term::eq, depth),
        Term::Lt(lhs, rhs) => lift_ite_in_binary_pred(lhs, rhs, Term::lt, depth),
        Term::Le(lhs, rhs) => lift_ite_in_binary_pred(lhs, rhs, Term::le, depth),
        other => Ok(other.clone()),
    }
}

fn lift_ite_in_binary_pred<F>(
    lhs: &Term,
    rhs: &Term,
    build: F,
    depth: usize,
) -> Result<Term, UnknownReason>
where
    F: Fn(Term, Term) -> Term + Copy,
{
    if let Some((cond, t_lhs, e_lhs)) = extract_first_ite(lhs) {
        if depth == 0 {
            return Err(UnknownReason::IncompleteTheory);
        }
        let then_branch = lift_ite_in_binary_pred(&t_lhs, rhs, build, depth - 1)?;
        let else_branch = lift_ite_in_binary_pred(&e_lhs, rhs, build, depth - 1)?;
        let cond_lifted = lift_ite_in_bool(&cond, depth - 1)?;
        return Ok(Term::ite(cond_lifted, then_branch, else_branch));
    }
    if let Some((cond, t_rhs, e_rhs)) = extract_first_ite(rhs) {
        if depth == 0 {
            return Err(UnknownReason::IncompleteTheory);
        }
        let then_branch = lift_ite_in_binary_pred(lhs, &t_rhs, build, depth - 1)?;
        let else_branch = lift_ite_in_binary_pred(lhs, &e_rhs, build, depth - 1)?;
        let cond_lifted = lift_ite_in_bool(&cond, depth - 1)?;
        return Ok(Term::ite(cond_lifted, then_branch, else_branch));
    }
    Ok(build(lhs.clone(), rhs.clone()))
}

/// Finds the first `Ite(c, t, e)` inside a value term and returns `(c, term[ite -> t], term[ite -> e])`.
fn extract_first_ite(term: &Term) -> Option<(Term, Term, Term)> {
    match term {
        Term::Ite(c, t, e) => Some(((**c).clone(), (**t).clone(), (**e).clone())),
        Term::Add(items) => {
            for (idx, item) in items.iter().enumerate() {
                if let Some((c, t, e)) = extract_first_ite(item) {
                    let mut then_items = items.clone();
                    let mut else_items = items.clone();
                    then_items[idx] = t;
                    else_items[idx] = e;
                    return Some((c, Term::Add(then_items), Term::Add(else_items)));
                }
            }
            None
        }
        Term::Sub(a, b) => {
            if let Some((c, t, e)) = extract_first_ite(a) {
                return Some((c, Term::sub(t, (**b).clone()), Term::sub(e, (**b).clone())));
            }
            if let Some((c, t, e)) = extract_first_ite(b) {
                return Some((c, Term::sub((**a).clone(), t), Term::sub((**a).clone(), e)));
            }
            None
        }
        Term::Mul(a, b) => {
            if let Some((c, t, e)) = extract_first_ite(a) {
                return Some((c, Term::mul(t, (**b).clone()), Term::mul(e, (**b).clone())));
            }
            if let Some((c, t, e)) = extract_first_ite(b) {
                return Some((c, Term::mul((**a).clone(), t), Term::mul((**a).clone(), e)));
            }
            None
        }
        Term::Select(a, i) => {
            if let Some((c, t, e)) = extract_first_ite(a) {
                return Some((
                    c,
                    Term::select(t, (**i).clone()),
                    Term::select(e, (**i).clone()),
                ));
            }
            if let Some((c, t, e)) = extract_first_ite(i) {
                return Some((
                    c,
                    Term::select((**a).clone(), t),
                    Term::select((**a).clone(), e),
                ));
            }
            None
        }
        Term::Store(a, i, v) => {
            if let Some((c, t, e)) = extract_first_ite(a) {
                return Some((
                    c,
                    Term::store(t, (**i).clone(), (**v).clone()),
                    Term::store(e, (**i).clone(), (**v).clone()),
                ));
            }
            if let Some((c, t, e)) = extract_first_ite(i) {
                return Some((
                    c,
                    Term::store((**a).clone(), t, (**v).clone()),
                    Term::store((**a).clone(), e, (**v).clone()),
                ));
            }
            if let Some((c, t, e)) = extract_first_ite(v) {
                return Some((
                    c,
                    Term::store((**a).clone(), (**i).clone(), t),
                    Term::store((**a).clone(), (**i).clone(), e),
                ));
            }
            None
        }
        Term::ConstBool(_)
        | Term::ConstInt(_)
        | Term::Var(_)
        | Term::Not(_)
        | Term::And(_)
        | Term::Or(_)
        | Term::Implies(_, _)
        | Term::Eq(_, _)
        | Term::Lt(_, _)
        | Term::Le(_, _) => None,
    }
}

// ---------------------------------------------------------------------------
// Affine linear expression & difference-logic + interval + EUF theory solver
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct LinearExpr {
    constant: i128,
    coeffs: BTreeMap<String, i128>,
}

impl LinearExpr {
    fn from_term(term: &Term, decls: &BTreeMap<String, Sort>) -> Option<Self> {
        match term {
            Term::ConstInt(n) => Some(Self {
                constant: i128::from(*n),
                coeffs: BTreeMap::new(),
            }),
            Term::Var(name) => {
                if let Some(sort) = decls.get(name)
                    && !matches!(sort, Sort::Int)
                {
                    return None;
                }
                let mut coeffs = BTreeMap::new();
                coeffs.insert(name.clone(), 1);
                Some(Self {
                    constant: 0,
                    coeffs,
                })
            }
            Term::Add(items) => {
                let mut acc = Self::default();
                for item in items {
                    let sub = Self::from_term(item, decls)?;
                    acc.add_assign(&sub)?;
                }
                Some(acc)
            }
            Term::Sub(lhs, rhs) => {
                let mut l = Self::from_term(lhs, decls)?;
                let mut r = Self::from_term(rhs, decls)?;
                r.scale(-1)?;
                l.add_assign(&r)?;
                Some(l)
            }
            Term::Mul(lhs, rhs) => {
                let l = Self::from_term(lhs, decls)?;
                let r = Self::from_term(rhs, decls)?;
                if l.coeffs.is_empty() {
                    let mut scaled = r;
                    scaled.scale(l.constant)?;
                    Some(scaled)
                } else if r.coeffs.is_empty() {
                    let mut scaled = l;
                    scaled.scale(r.constant)?;
                    Some(scaled)
                } else {
                    None // non-linear multiplication
                }
            }
            _ => None,
        }
    }

    fn add_assign(&mut self, other: &Self) -> Option<()> {
        self.constant = self.constant.checked_add(other.constant)?;
        for (var, &coeff) in &other.coeffs {
            let entry = self.coeffs.entry(var.clone()).or_insert(0);
            *entry = entry.checked_add(coeff)?;
            if *entry == 0 {
                self.coeffs.remove(var);
            }
        }
        Some(())
    }

    fn scale(&mut self, factor: i128) -> Option<()> {
        if factor == 0 {
            self.constant = 0;
            self.coeffs.clear();
            return Some(());
        }
        self.constant = self.constant.checked_mul(factor)?;
        for val in self.coeffs.values_mut() {
            *val = val.checked_mul(factor)?;
        }
        Some(())
    }
}

/// Union-Find with congruence closure over ground subterms.
struct CongruenceClosure {
    terms: Vec<Term>,
    term_ids: BTreeMap<Term, usize>,
    parent: Vec<usize>,
}

impl CongruenceClosure {
    fn new() -> Self {
        Self {
            terms: Vec::new(),
            term_ids: BTreeMap::new(),
            parent: Vec::new(),
        }
    }

    fn intern(&mut self, term: &Term) -> usize {
        if let Some(&id) = self.term_ids.get(term) {
            return id;
        }
        // Intern children first so compound terms can inspect child equivalence classes.
        match term {
            Term::Not(a) => {
                self.intern(a);
            }
            Term::And(xs) | Term::Or(xs) | Term::Add(xs) => {
                for x in xs {
                    self.intern(x);
                }
            }
            Term::Implies(a, b)
            | Term::Eq(a, b)
            | Term::Lt(a, b)
            | Term::Le(a, b)
            | Term::Sub(a, b)
            | Term::Mul(a, b)
            | Term::Select(a, b) => {
                self.intern(a);
                self.intern(b);
            }
            Term::Ite(a, b, c) | Term::Store(a, b, c) => {
                self.intern(a);
                self.intern(b);
                self.intern(c);
            }
            Term::ConstBool(_) | Term::ConstInt(_) | Term::Var(_) => {}
        }

        let id = self.terms.len();
        self.terms.push(term.clone());
        self.term_ids.insert(term.clone(), id);
        self.parent.push(id);
        id
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) -> bool {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return false;
        }
        if ra < rb {
            self.parent[rb] = ra;
        } else {
            self.parent[ra] = rb;
        }
        true
    }

    fn close_congruence(&mut self, budget: &mut VerifyBudget) -> Result<(), UnknownReason> {
        let mut changed = true;
        while changed {
            changed = false;
            budget
                .charge_ops(1)
                .map_err(UnknownReason::BudgetExhausted)?;

            let mut sig_map: BTreeMap<(u8, Vec<usize>), usize> = BTreeMap::new();
            let count = self.terms.len();
            for id in 0..count {
                let sig = self.signature(id);
                if let Some(key) = sig {
                    if let Some(&prev_id) = sig_map.get(&key) {
                        if self.union(prev_id, id) {
                            changed = true;
                        }
                    } else {
                        sig_map.insert(key, id);
                    }
                }
            }
        }
        Ok(())
    }

    fn signature(&mut self, id: usize) -> Option<(u8, Vec<usize>)> {
        let term = self.terms[id].clone();
        match term {
            Term::Select(a, i) => {
                let ra = self.find(self.term_ids[&*a]);
                let ri = self.find(self.term_ids[&*i]);
                Some((1, vec![ra, ri]))
            }
            Term::Store(a, i, v) => {
                let ra = self.find(self.term_ids[&*a]);
                let ri = self.find(self.term_ids[&*i]);
                let rv = self.find(self.term_ids[&*v]);
                Some((2, vec![ra, ri, rv]))
            }
            Term::Add(xs) => {
                let mut args = Vec::with_capacity(xs.len());
                for x in &xs {
                    args.push(self.find(self.term_ids[x]));
                }
                Some((3, args))
            }
            Term::Sub(a, b) => {
                let ra = self.find(self.term_ids[&*a]);
                let rb = self.find(self.term_ids[&*b]);
                Some((4, vec![ra, rb]))
            }
            Term::Mul(a, b) => {
                let ra = self.find(self.term_ids[&*a]);
                let rb = self.find(self.term_ids[&*b]);
                Some((5, vec![ra, rb]))
            }
            Term::Ite(c, t, e) => {
                let rc = self.find(self.term_ids[&*c]);
                let rt = self.find(self.term_ids[&*t]);
                let re = self.find(self.term_ids[&*e]);
                Some((6, vec![rc, rt, re]))
            }
            _ => None,
        }
    }

    fn check_constant_conflict(&mut self) -> Option<String> {
        let mut class_int: BTreeMap<usize, i64> = BTreeMap::new();
        let mut class_bool: BTreeMap<usize, bool> = BTreeMap::new();
        let count = self.terms.len();
        for id in 0..count {
            let root = self.find(id);
            match self.terms[id] {
                Term::ConstInt(v) => {
                    if let Some(&prev) = class_int.get(&root) {
                        if prev != v {
                            return Some(format!("congruence equated {prev} and {v}"));
                        }
                    } else {
                        class_int.insert(root, v);
                    }
                }
                Term::ConstBool(b) => {
                    if let Some(&prev) = class_bool.get(&root) {
                        if prev != b {
                            return Some(format!("congruence equated {prev} and {b}"));
                        }
                    } else {
                        class_bool.insert(root, b);
                    }
                }
                _ => {}
            }
        }
        None
    }
}

enum TheoryVerdict {
    Consistent {
        int_values: BTreeMap<String, i64>,
        incomplete: bool,
    },
    Conflict(ProofStep),
    NeedIntDiseqSplit(Term, Term),
}

// ---------------------------------------------------------------------------
// DPLL(T) solver loop
// ---------------------------------------------------------------------------

struct DpllTSolver<'a> {
    cnf: CnfBuilder<'a>,
    decls: &'a BTreeMap<String, Sort>,
    original_assertions: &'a [Term],
    assignment: Vec<Option<bool>>,
    proof_trace: ProofTrace,
    encountered_incomplete: bool,
    split_lemmas_added: usize,
    max_split_lemmas: usize,
    seen_diseq_splits: BTreeSet<(Term, Term)>,
}

impl<'a> DpllTSolver<'a> {
    fn new(
        cnf: CnfBuilder<'a>,
        decls: &'a BTreeMap<String, Sort>,
        original_assertions: &'a [Term],
        max_split_lemmas: usize,
    ) -> Self {
        let atom_count = cnf.atoms.len();
        Self {
            cnf,
            decls,
            original_assertions,
            assignment: vec![None; atom_count],
            proof_trace: ProofTrace::default(),
            encountered_incomplete: false,
            split_lemmas_added: 0,
            max_split_lemmas,
            seen_diseq_splits: BTreeSet::new(),
        }
    }

    fn solve(&mut self, budget: &mut VerifyBudget) -> CheckSatResult {
        match self.search(budget) {
            Ok(Some(model)) => CheckSatResult::Sat(model),
            Ok(None) => {
                if self.encountered_incomplete {
                    CheckSatResult::Unknown(UnknownReason::IncompleteTheory)
                } else {
                    CheckSatResult::Unsat(self.proof_trace.clone())
                }
            }
            Err(reason) => CheckSatResult::Unknown(reason),
        }
    }

    fn eval_lit(&self, lit: Literal) -> Option<bool> {
        self.assignment[lit.atom].map(|v| if lit.negated { !v } else { v })
    }

    fn search(&mut self, budget: &mut VerifyBudget) -> Result<Option<Model>, UnknownReason> {
        budget
            .charge_ops(1)
            .map_err(UnknownReason::BudgetExhausted)?;

        let saved_assignment = self.assignment.clone();

        // 1. Unit propagation fixpoint.
        loop {
            let mut propagated = false;
            for clause_idx in 0..self.cnf.clauses.len() {
                budget
                    .charge_ops(1)
                    .map_err(UnknownReason::BudgetExhausted)?;
                let mut satisfied = false;
                let mut unassigned_lit: Option<Literal> = None;
                let mut unassigned_count = 0usize;

                for &lit in &self.cnf.clauses[clause_idx] {
                    match self.eval_lit(lit) {
                        Some(true) => {
                            satisfied = true;
                            break;
                        }
                        Some(false) => {}
                        None => {
                            unassigned_count += 1;
                            unassigned_lit = Some(lit);
                        }
                    }
                }

                if satisfied {
                    continue;
                }
                if unassigned_count == 0 {
                    self.proof_trace.steps.push(ProofStep::PropositionalConflict {
                        clause_index: clause_idx,
                    });
                    self.proof_trace.branches_closed += 1;
                    self.assignment = saved_assignment;
                    return Ok(None);
                }
                if unassigned_count == 1
                    && let Some(lit) = unassigned_lit
                {
                    let val = !lit.negated;
                    self.assignment[lit.atom] = Some(val);
                    self.proof_trace.steps.push(ProofStep::UnitPropagation {
                        atom: self.cnf.atoms[lit.atom].label(),
                        value: val,
                    });
                    propagated = true;
                }
            }
            if !propagated {
                break;
            }
        }

        // 2. Theory consistency check on current partial assignment.
        match self.check_theory(budget)? {
            TheoryVerdict::Conflict(step) => {
                self.proof_trace.steps.push(step);
                self.proof_trace.branches_closed += 1;
                self.assignment = saved_assignment;
                Ok(None)
            }
            TheoryVerdict::NeedIntDiseqSplit(lhs, rhs) => {
                // Sound trichotomy lemma for integers: (lhs = rhs) \/ (lhs < rhs) \/ (rhs < lhs).
                let eq_id = self.cnf.intern_atom(Atom::Eq(lhs.clone(), rhs.clone()));
                let lt_id = self.cnf.intern_atom(Atom::Lt(lhs.clone(), rhs.clone()));
                let gt_id = self.cnf.intern_atom(Atom::Lt(rhs, lhs));
                while self.assignment.len() < self.cnf.atoms.len() {
                    self.assignment.push(None);
                }
                self.cnf.clauses.push(vec![
                    Literal::pos(eq_id),
                    Literal::pos(lt_id),
                    Literal::pos(gt_id),
                ]);
                // Re-enter search with the new lemma active on this branch.
                let res = self.search(budget)?;
                if res.is_some() {
                    return Ok(res);
                }
                self.assignment = saved_assignment;
                Ok(None)
            }
            TheoryVerdict::Consistent {
                int_values,
                incomplete,
            } => {
                // 3. Pick next unassigned atom that appears in an unsatisfied clause.
                let next_atom = self.pick_branch_atom();
                if let Some(atom_id) = next_atom {
                    for branch_val in [true, false] {
                        self.proof_trace.steps.push(ProofStep::CaseSplit {
                            atom: self.cnf.atoms[atom_id].label(),
                            value: branch_val,
                        });
                        let before_branch = self.assignment.clone();
                        self.assignment[atom_id] = Some(branch_val);
                        if let Some(model) = self.search(budget)? {
                            return Ok(Some(model));
                        }
                        self.assignment = before_branch;
                    }
                    self.assignment = saved_assignment;
                    return Ok(None);
                }

                // 4. All clauses are satisfied — construct and concretely verify model.
                let model = self.build_model(&int_values);
                if model.verifies_all(self.original_assertions) {
                    return Ok(Some(model));
                }

                // Model did not verify all original assertions (incomplete theory fragment).
                if incomplete || !self.original_assertions.is_empty() {
                    self.encountered_incomplete = true;
                }
                self.assignment = saved_assignment;
                Ok(None)
            }
        }
    }

    fn pick_branch_atom(&self) -> Option<usize> {
        for clause in &self.cnf.clauses {
            let mut satisfied = false;
            let mut candidate = None;
            for &lit in clause {
                match self.eval_lit(lit) {
                    Some(true) => {
                        satisfied = true;
                        break;
                    }
                    Some(false) => {}
                    None => {
                        if candidate.is_none() {
                            candidate = Some(lit.atom);
                        }
                    }
                }
            }
            if !satisfied && candidate.is_some() {
                return candidate;
            }
        }
        None
    }

    fn build_model(&self, int_values: &BTreeMap<String, i64>) -> Model {
        let mut model = default_model_for_decls(self.decls);
        for (idx, atom) in self.cnf.atoms.iter().enumerate() {
            if let Atom::BoolVar(name) = atom {
                let val = self.assignment[idx].unwrap_or(false);
                model.bools.insert(name.clone(), val);
            }
        }
        for (name, &val) in int_values {
            model.ints.insert(name.clone(), val);
        }
        model
    }

    fn check_theory(&mut self, budget: &mut VerifyBudget) -> Result<TheoryVerdict, UnknownReason> {
        let mut euf = CongruenceClosure::new();
        let mut disequalities: Vec<(Term, Term)> = Vec::new();
        let mut linear_le_zero: Vec<LinearExpr> = Vec::new();
        let mut incomplete = false;

        for (idx, val_opt) in self.assignment.iter().enumerate() {
            let Some(val) = *val_opt else {
                continue;
            };
            budget
                .charge_ops(1)
                .map_err(UnknownReason::BudgetExhausted)?;

            match &self.cnf.atoms[idx] {
                Atom::BoolVar(_) | Atom::Tseitin(_) => {}
                Atom::Opaque(_) => {
                    incomplete = true;
                }
                Atom::Eq(lhs, rhs) => {
                    let lid = euf.intern(lhs);
                    let rid = euf.intern(rhs);
                    if val {
                        euf.union(lid, rid);
                        if let (Some(mut diff1), Some(r_expr)) = (
                            LinearExpr::from_term(lhs, self.decls),
                            LinearExpr::from_term(rhs, self.decls),
                        ) {
                            let mut neg_r = r_expr;
                            if neg_r.scale(-1).is_some() && diff1.add_assign(&neg_r).is_some() {
                                let mut diff2 = diff1.clone();
                                if diff2.scale(-1).is_some() {
                                    linear_le_zero.push(diff1);
                                    linear_le_zero.push(diff2);
                                }
                            }
                        }
                    } else {
                        disequalities.push((lhs.clone(), rhs.clone()));
                    }
                }
                Atom::Lt(lhs, rhs) => {
                    match (
                        LinearExpr::from_term(lhs, self.decls),
                        LinearExpr::from_term(rhs, self.decls),
                    ) {
                        (Some(mut l), Some(mut r)) => {
                            if val {
                                // lhs < rhs  <=>  lhs - rhs + 1 <= 0
                                if r.scale(-1).is_some()
                                    && l.add_assign(&r).is_some()
                                    && let Some(c) = l.constant.checked_add(1)
                                {
                                    l.constant = c;
                                    linear_le_zero.push(l);
                                } else {
                                    incomplete = true;
                                }
                            } else {
                                // !(lhs < rhs)  <=>  rhs - lhs <= 0
                                if l.scale(-1).is_some() && r.add_assign(&l).is_some() {
                                    linear_le_zero.push(r);
                                } else {
                                    incomplete = true;
                                }
                            }
                        }
                        _ => {
                            incomplete = true;
                        }
                    }
                }
                Atom::Le(lhs, rhs) => {
                    match (
                        LinearExpr::from_term(lhs, self.decls),
                        LinearExpr::from_term(rhs, self.decls),
                    ) {
                        (Some(mut l), Some(mut r)) => {
                            if val {
                                // lhs <= rhs  <=>  lhs - rhs <= 0
                                if r.scale(-1).is_some() && l.add_assign(&r).is_some() {
                                    linear_le_zero.push(l);
                                } else {
                                    incomplete = true;
                                }
                            } else {
                                // !(lhs <= rhs)  <=>  rhs - lhs + 1 <= 0
                                if l.scale(-1).is_some()
                                    && r.add_assign(&l).is_some()
                                    && let Some(c) = r.constant.checked_add(1)
                                {
                                    r.constant = c;
                                    linear_le_zero.push(r);
                                } else {
                                    incomplete = true;
                                }
                            }
                        }
                        _ => {
                            incomplete = true;
                        }
                    }
                }
            }
        }

        // 1. Congruence closure conflict detection.
        euf.close_congruence(budget)?;
        if let Some(detail) = euf.check_constant_conflict() {
            return Ok(TheoryVerdict::Conflict(ProofStep::CongruenceConflict {
                detail,
            }));
        }
        for (lhs, rhs) in &disequalities {
            let lid = euf.intern(lhs);
            let rid = euf.intern(rhs);
            if euf.find(lid) == euf.find(rid) {
                return Ok(TheoryVerdict::Conflict(ProofStep::CongruenceConflict {
                    detail: format!(
                        "congruence equated {} and {} despite disequality",
                        lhs.to_smt2(),
                        rhs.to_smt2()
                    ),
                }));
            }
        }

        // 2. Difference-logic graph + Bellman-Ford negative cycle detection.
        let mut var_ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut id_vars: Vec<String> = Vec::new();
        // Node 0 is the implicit zero reference node `v_0`.
        let mut get_var_id = |name: &str| -> usize {
            if let Some(&id) = var_ids.get(name) {
                id
            } else {
                let id = id_vars.len() + 1;
                var_ids.insert(name.to_owned(), id);
                id_vars.push(name.to_owned());
                id
            }
        };

        // Edges (u, v, w) represent: val(v) - val(u) <= w.
        let mut edges: Vec<(usize, usize, i128)> = Vec::new();
        let mut general_linear: Vec<LinearExpr> = Vec::new();

        for expr in &linear_le_zero {
            match expr.coeffs.len() {
                0 => {
                    if expr.constant > 0 {
                        return Ok(TheoryVerdict::Conflict(ProofStep::ConstantConflict {
                            detail: format!("arithmetic contradiction: {} <= 0", expr.constant),
                        }));
                    }
                }
                1 => {
                    let (var, &coeff) = expr.coeffs.iter().next().expect("len == 1");
                    let vid = get_var_id(var);
                    if coeff > 0 {
                        // coeff * x + c <= 0  =>  x <= floor(-c / coeff)
                        let ub = (-expr.constant).div_euclid(coeff);
                        edges.push((0, vid, ub));
                    } else {
                        // -k * x + c <= 0 (k = -coeff > 0)  =>  -x <= floor(-c / k)
                        let k = -coeff;
                        let neg_lb = (-expr.constant).div_euclid(k);
                        edges.push((vid, 0, neg_lb));
                    }
                }
                2 => {
                    let mut iter = expr.coeffs.iter();
                    let (v1, &c1) = iter.next().expect("len == 2");
                    let (v2, &c2) = iter.next().expect("len == 2");
                    if c1 == -c2 {
                        let id1 = get_var_id(v1);
                        let id2 = get_var_id(v2);
                        if c1 > 0 {
                            // c1 * (v1 - v2) + c <= 0  =>  v1 - v2 <= floor(-c / c1)
                            let bound = (-expr.constant).div_euclid(c1);
                            edges.push((id2, id1, bound));
                        } else {
                            // c2 * (v2 - v1) + c <= 0  =>  v2 - v1 <= floor(-c / c2)
                            let bound = (-expr.constant).div_euclid(c2);
                            edges.push((id1, id2, bound));
                        }
                    } else {
                        general_linear.push(expr.clone());
                    }
                }
                _ => {
                    general_linear.push(expr.clone());
                }
            }
        }

        let num_nodes = id_vars.len() + 1;
        let mut dist = vec![0i128; num_nodes];

        for _ in 0..num_nodes.saturating_sub(1) {
            let mut any_relaxed = false;
            for &(u, v, w) in &edges {
                budget
                    .charge_ops(1)
                    .map_err(UnknownReason::BudgetExhausted)?;
                if let Some(cand) = dist[u].checked_add(w)
                    && cand < dist[v]
                {
                    dist[v] = cand;
                    any_relaxed = true;
                }
            }
            if !any_relaxed {
                break;
            }
        }

        // Negative-cycle check (one extra relaxation pass).
        for &(u, v, w) in &edges {
            budget
                .charge_ops(1)
                .map_err(UnknownReason::BudgetExhausted)?;
            if let Some(cand) = dist[u].checked_add(w)
                && cand < dist[v]
            {
                return Ok(TheoryVerdict::Conflict(ProofStep::DiffNegativeCycle {
                    cycle_weight: cand.saturating_sub(dist[v]),
                    edge_count: edges.len(),
                }));
            }
        }

        // 3. Sound interval bound propagation for general multi-variable linear constraints.
        if !general_linear.is_empty() {
            let (lbs, ubs) = compute_var_bounds(num_nodes, &edges, budget)?;
            for expr in &general_linear {
                let mut min_sum: Option<i128> = Some(expr.constant);
                for (var, &coeff) in &expr.coeffs {
                    let Some(&vid) = var_ids.get(var) else {
                        min_sum = None;
                        break;
                    };
                    let term_min = if coeff > 0 {
                        lbs[vid].and_then(|lb| lb.checked_mul(coeff))
                    } else {
                        ubs[vid].and_then(|ub| ub.checked_mul(coeff))
                    };
                    min_sum = match (min_sum, term_min) {
                        (Some(acc), Some(t)) => acc.checked_add(t),
                        _ => None,
                    };
                }
                if let Some(min_val) = min_sum
                    && min_val > 0
                {
                    return Ok(TheoryVerdict::Conflict(ProofStep::IntervalConflict {
                        min_value: min_val,
                    }));
                }
            }
        }

        // 4. Split integer disequalities `a != b` via trichotomy `(a < b) \/ (b < a)` when needed.
        if self.split_lemmas_added < self.max_split_lemmas {
            for (lhs, rhs) in &disequalities {
                if LinearExpr::from_term(lhs, self.decls).is_some()
                    && LinearExpr::from_term(rhs, self.decls).is_some()
                {
                    let key = (lhs.clone(), rhs.clone());
                    if !self.seen_diseq_splits.contains(&key) {
                        self.seen_diseq_splits.insert(key);
                        self.split_lemmas_added += 1;
                        return Ok(TheoryVerdict::NeedIntDiseqSplit(lhs.clone(), rhs.clone()));
                    }
                }
            }
        } else if !disequalities.is_empty() {
            incomplete = true;
        }

        // 5. Extract candidate integer model normalized to `val(v_0) = 0`.
        let mut int_values = BTreeMap::new();
        let zero_offset = dist[0];
        for (idx, var_name) in id_vars.iter().enumerate() {
            let raw = dist[idx + 1].saturating_sub(zero_offset);
            if let Ok(narrow) = i64::try_from(raw) {
                int_values.insert(var_name.clone(), narrow);
            } else {
                incomplete = true;
            }
        }

        Ok(TheoryVerdict::Consistent {
            int_values,
            incomplete,
        })
    }
}

/// Computes sound lower and upper bounds for every node relative to `v_0` (node 0)
/// via shortest paths from `0` (upper bounds) and reversed shortest paths from `0` (lower bounds).
fn compute_var_bounds(
    num_nodes: usize,
    edges: &[(usize, usize, i128)],
    budget: &mut VerifyBudget,
) -> Result<(Vec<Option<i128>>, Vec<Option<i128>>), UnknownReason> {
    let mut ub: Vec<Option<i128>> = vec![None; num_nodes];
    ub[0] = Some(0);
    for _ in 0..num_nodes.saturating_sub(1) {
        let mut changed = false;
        for &(u, v, w) in edges {
            budget
                .charge_ops(1)
                .map_err(UnknownReason::BudgetExhausted)?;
            if let Some(du) = ub[u]
                && let Some(cand) = du.checked_add(w)
                && ub[v].is_none_or(|cur| cand < cur)
            {
                ub[v] = Some(cand);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Reversed edges: `val(v) - val(u) <= w` implies `-val(u) <= w - val(v)`,
    // so shortest path from 0 in reversed graph gives upper bound on `-val(u)`, i.e. `-lb(u)`.
    let mut neg_lb: Vec<Option<i128>> = vec![None; num_nodes];
    neg_lb[0] = Some(0);
    for _ in 0..num_nodes.saturating_sub(1) {
        let mut changed = false;
        for &(u, v, w) in edges {
            budget
                .charge_ops(1)
                .map_err(UnknownReason::BudgetExhausted)?;
            if let Some(dv) = neg_lb[v]
                && let Some(cand) = dv.checked_add(w)
                && neg_lb[u].is_none_or(|cur| cand < cur)
            {
                neg_lb[u] = Some(cand);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let lb = neg_lb
        .into_iter()
        .map(|opt| opt.and_then(i128::checked_neg))
        .collect();
    Ok((lb, ub))
}
