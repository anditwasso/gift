#![forbid(unsafe_code)]
#![allow(clippy::should_implement_trait)]
//! Typed SMT-LIB2 v2.6 AST, deterministic script emitter, sound built-in Tier 1
//! decision procedure (`BuiltinDecisionEngine`), and fixed-degree `d` AARA
//! binomial-basis LP cost semantics verifier.
//!
//! Strictly `#![forbid(unsafe_code)]`, zero external dependencies, deterministic
//! `BTreeMap`/`BTreeSet` iteration, and `VerifyBudget` (`op_count` only).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::{UnknownReason, VerifyBudget};

/// SMT-LIB2 v2.6 logic identifier supported by `gift-verify`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SmtLogic {
    QfLia,
    QfBv,
    QfAuflia,
}

impl SmtLogic {
    /// Returns the canonical SMT-LIB2 logic name string.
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
    Bool,
    Int,
    BitVec(u32),
    Array(Box<Sort>, Box<Sort>),
    Adt(String),
}

impl Sort {
    /// Formats this sort in SMT-LIB2 v2.6 syntax.
    #[must_use]
    pub fn to_smt2(&self) -> String {
        match self {
            Self::Bool => String::from("Bool"),
            Self::Int => String::from("Int"),
            Self::BitVec(w) => format!("(_ BitVec {w})"),
            Self::Array(i, e) => format!("(Array {} {})", i.to_smt2(), e.to_smt2()),
            Self::Adt(name) => format_symbol(name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdtField {
    pub name: String,
    pub sort: Sort,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdtConstructor {
    pub name: String,
    pub fields: Vec<AdtField>,
}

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

macro_rules! term_bin_ctors {
    ($($fn_name:ident => $variant:ident),* $(,)?) => {
        $(
            /// Constructs a binary SMT-LIB2 term node.
            #[must_use]
            pub fn $fn_name(lhs: Self, rhs: Self) -> Self { Self::$variant(Box::new(lhs), Box::new(rhs)) }
        )*
    };
}

impl Term {
    /// Constructs a Boolean constant term.
    #[must_use]
    pub const fn bool_val(value: bool) -> Self {
        Self::ConstBool(value)
    }
    /// Constructs a 64-bit signed integer constant term.
    #[must_use]
    pub const fn int_val(value: i64) -> Self {
        Self::ConstInt(value)
    }
    /// Constructs a symbolic variable reference term.
    #[must_use]
    pub fn var(name: impl Into<String>) -> Self {
        Self::Var(name.into())
    }
    /// Constructs a logical negation term.
    #[must_use]
    pub fn not(inner: Self) -> Self {
        Self::Not(Box::new(inner))
    }
    /// Constructs an n-ary logical conjunction term.
    #[must_use]
    pub fn and(terms: Vec<Self>) -> Self {
        Self::And(terms)
    }
    /// Constructs an n-ary logical disjunction term.
    #[must_use]
    pub fn or(terms: Vec<Self>) -> Self {
        Self::Or(terms)
    }
    /// Constructs an n-ary integer addition term.
    #[must_use]
    pub fn add(terms: Vec<Self>) -> Self {
        Self::Add(terms)
    }
    /// Constructs an inequality term `(not (= lhs rhs))`.
    #[must_use]
    pub fn neq(lhs: Self, rhs: Self) -> Self {
        Self::not(Self::eq(lhs, rhs))
    }
    /// Constructs a strict greater-than comparison term.
    #[must_use]
    pub fn gt(lhs: Self, rhs: Self) -> Self {
        Self::lt(rhs, lhs)
    }
    /// Constructs a greater-than-or-equal comparison term.
    #[must_use]
    pub fn ge(lhs: Self, rhs: Self) -> Self {
        Self::le(rhs, lhs)
    }
    term_bin_ctors!(implies => Implies, eq => Eq, lt => Lt, le => Le, sub => Sub, mul => Mul, select => Select);
    /// Constructs an if-then-else term.
    #[must_use]
    pub fn ite(cond: Self, then_branch: Self, else_branch: Self) -> Self {
        Self::Ite(Box::new(cond), Box::new(then_branch), Box::new(else_branch))
    }
    /// Constructs an SMT array store term.
    #[must_use]
    pub fn store(array: Self, index: Self, value: Self) -> Self {
        Self::Store(Box::new(array), Box::new(index), Box::new(value))
    }

    /// Formats this term in SMT-LIB2 v2.6 S-expression syntax.
    #[must_use]
    pub fn to_smt2(&self) -> String {
        let mut out = String::new();
        self.write_smt2(&mut out);
        out
    }

    fn write_smt2(&self, out: &mut String) {
        match self {
            Self::ConstBool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::ConstInt(v) => {
                let w = i128::from(*v);
                if w < 0 {
                    let _ = write!(out, "(- {})", -w);
                } else {
                    let _ = write!(out, "{w}");
                }
            }
            Self::Var(name) => out.push_str(&format_symbol(name)),
            Self::Not(a) => write_sexp(out, "not", &[a]),
            Self::And(xs) => write_nary(out, "and", "true", xs),
            Self::Or(xs) => write_nary(out, "or", "false", xs),
            Self::Add(xs) => write_nary(out, "+", "0", xs),
            Self::Implies(a, b) => write_sexp(out, "=>", &[a, b]),
            Self::Eq(a, b) => write_sexp(out, "=", &[a, b]),
            Self::Lt(a, b) => write_sexp(out, "<", &[a, b]),
            Self::Le(a, b) => write_sexp(out, "<=", &[a, b]),
            Self::Sub(a, b) => write_sexp(out, "-", &[a, b]),
            Self::Mul(a, b) => write_sexp(out, "*", &[a, b]),
            Self::Select(a, i) => write_sexp(out, "select", &[a, i]),
            Self::Ite(c, t, e) => write_sexp(out, "ite", &[c, t, e]),
            Self::Store(a, i, v) => write_sexp(out, "store", &[a, i, v]),
        }
    }
}

fn write_sexp(out: &mut String, op: &str, args: &[&Term]) {
    let _ = write!(out, "({op}");
    for arg in args {
        out.push(' ');
        arg.write_smt2(out);
    }
    out.push(')');
}

fn write_nary(out: &mut String, op: &str, empty: &str, terms: &[Term]) {
    match terms {
        [] => out.push_str(empty),
        [single] => single.write_smt2(out),
        many => {
            let _ = write!(out, "({op}");
            for t in many {
                out.push(' ');
                t.write_smt2(out);
            }
            out.push(')');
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
    /// Creates a new SMT-LIB2 script configured with `logic`, proofs, and models enabled.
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
    /// Declares a constant symbol with the given `sort` in the script.
    pub fn declare_const(&mut self, name: impl Into<String>, sort: Sort) -> &mut Self {
        self.decls.insert(name.into(), sort);
        self
    }
    /// Registers an algebraic datatype declaration in the script.
    pub fn declare_adt(&mut self, decl: AdtDecl) -> &mut Self {
        self.adts.push(decl);
        self
    }
    /// Appends a Boolean assertion to the script.
    pub fn assert(&mut self, term: Term) -> &mut Self {
        self.assertions.push(term);
        self
    }
    /// Clones this script with `(not conjecture)` appended for refutation checking.
    #[must_use]
    pub fn with_negated_conjecture(&self, conjecture: &Term) -> Self {
        let mut cloned = self.clone();
        cloned.assertions.push(Term::not(conjecture.clone()));
        cloned
    }
    /// Renders this script into deterministic SMT-LIB2 v2.6 text.
    #[must_use]
    pub fn emit_smt2(&self) -> String {
        emit_smt2(self)
    }
}

/// Deterministic SMT-LIB2 v2.6 script printer.
#[must_use]
pub fn emit_smt2(script: &SmtScript) -> String {
    let mut out = String::new();
    for (enabled, opt) in [
        (script.produce_proofs, ":produce-proofs"),
        (script.produce_models, ":produce-models"),
    ] {
        if enabled {
            let _ = writeln!(out, "(set-option {opt} true)");
        }
    }
    let _ = writeln!(out, "(set-logic {})", script.logic.as_str());
    for adt in &script.adts {
        let _ = write!(out, "(declare-datatype {} (", format_symbol(&adt.name));
        for (idx, ctor) in adt.constructors.iter().enumerate() {
            if idx > 0 {
                out.push(' ');
            }
            let _ = write!(out, "({}", format_symbol(&ctor.name));
            for f in &ctor.fields {
                let _ = write!(out, " ({} {})", format_symbol(&f.name), f.sort.to_smt2());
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

const SIMPLE_SYMBOL_PUNCT: &[u8] = b"~!@$%^&*_-+=<>?/.";

fn format_symbol(name: &str) -> String {
    let simple = !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || SIMPLE_SYMBOL_PUNCT.contains(&b));
    if simple {
        name.to_owned()
    } else {
        format!("|{}|", name.replace(['|', '\\'], "_"))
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
    /// Formats a deterministic human-readable summary of Boolean and integer assignments.
    #[must_use]
    pub fn summary(&self) -> String {
        let parts: Vec<String> = self
            .bools
            .iter()
            .map(|(k, v)| format!("{k} = {v}"))
            .chain(self.ints.iter().map(|(k, v)| format!("{k} = {v}")))
            .collect();
        if parts.is_empty() {
            String::from("(empty model)")
        } else {
            parts.join(", ")
        }
    }
    fn eval_bool(&self, term: &Term) -> Option<bool> {
        match self.eval_term(term)? {
            EvalValue::Bool(b) => Some(b),
            EvalValue::Int(_) => None,
        }
    }
    fn eval_int(&self, term: &Term) -> Option<i128> {
        match self.eval_term(term)? {
            EvalValue::Int(n) => Some(n),
            EvalValue::Bool(_) => None,
        }
    }
    fn eval_fold_bool(&self, terms: &[Term], short_circuit: bool) -> Option<bool> {
        for t in terms {
            if self.eval_bool(t)? == short_circuit {
                return Some(short_circuit);
            }
        }
        Some(!short_circuit)
    }

    /// Evaluates `term` concretely under this model, returning `None` for unsupported/unbound subterms.
    #[must_use]
    pub fn eval_term(&self, term: &Term) -> Option<EvalValue> {
        match term {
            Term::ConstBool(b) => Some(EvalValue::Bool(*b)),
            Term::ConstInt(n) => Some(EvalValue::Int(i128::from(*n))),
            Term::Var(name) => self
                .bools
                .get(name)
                .map(|&b| EvalValue::Bool(b))
                .or_else(|| self.ints.get(name).map(|&n| EvalValue::Int(i128::from(n)))),
            Term::Not(a) => Some(EvalValue::Bool(!self.eval_bool(a)?)),
            Term::And(xs) => Some(EvalValue::Bool(self.eval_fold_bool(xs, false)?)),
            Term::Or(xs) => Some(EvalValue::Bool(self.eval_fold_bool(xs, true)?)),
            Term::Implies(a, b) => Some(EvalValue::Bool(!self.eval_bool(a)? || self.eval_bool(b)?)),
            Term::Eq(a, b) => match (self.eval_term(a)?, self.eval_term(b)?) {
                (EvalValue::Bool(x), EvalValue::Bool(y)) => Some(EvalValue::Bool(x == y)),
                (EvalValue::Int(x), EvalValue::Int(y)) => Some(EvalValue::Bool(x == y)),
                _ => None,
            },
            Term::Lt(a, b) => Some(EvalValue::Bool(self.eval_int(a)? < self.eval_int(b)?)),
            Term::Le(a, b) => Some(EvalValue::Bool(self.eval_int(a)? <= self.eval_int(b)?)),
            Term::Add(xs) => xs
                .iter()
                .try_fold(0i128, |acc, x| acc.checked_add(self.eval_int(x)?))
                .map(EvalValue::Int),
            Term::Sub(a, b) => self
                .eval_int(a)?
                .checked_sub(self.eval_int(b)?)
                .map(EvalValue::Int),
            Term::Mul(a, b) => self
                .eval_int(a)?
                .checked_mul(self.eval_int(b)?)
                .map(EvalValue::Int),
            Term::Ite(c, t, e) => self.eval_term(if self.eval_bool(c)? { t } else { e }),
            Term::Select(_, _) | Term::Store(_, _, _) => None,
        }
    }

    /// Returns `true` iff every term in `assertions` evaluates to `true` under this model.
    #[must_use]
    pub fn verifies_all(&self, assertions: &[Term]) -> bool {
        assertions
            .iter()
            .all(|t| self.eval_term(t) == Some(EvalValue::Bool(true)))
    }
}

/// Individual deduction step recorded in a [`ProofTrace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofStep {
    PropositionalConflict {
        clause_index: usize,
    },
    UnitPropagation {
        atom: String,
        value: bool,
    },
    CaseSplit {
        atom: String,
        value: bool,
    },
    CongruenceConflict {
        detail: String,
    },
    DiffNegativeCycle {
        cycle_weight: i128,
        edge_count: usize,
    },
    IntervalConflict {
        min_value: i128,
    },
    ConstantConflict {
        detail: String,
    },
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
    Sat(Model),
    Unsat(ProofTrace),
    Unknown(UnknownReason),
}

/// Built-in, sound, deterministic Tier 1 decision procedure (DPLL + EUF + QF_IDL + Intervals).
#[derive(Debug, Clone, Default)]
pub struct BuiltinDecisionEngine {
    max_ite_lift_depth: usize,
    max_split_lemmas: usize,
}

impl BuiltinDecisionEngine {
    /// Creates a deterministic Tier 1 decision engine with default ITE-lifting and lemma limits.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            max_ite_lift_depth: 8,
            max_split_lemmas: 64,
        }
    }

    /// Checks satisfiability of `script` within deterministic `budget` operation limits.
    pub fn check_sat(&self, script: &SmtScript, budget: &mut VerifyBudget) -> CheckSatResult {
        if script.assertions.is_empty() {
            return CheckSatResult::Sat(default_model_for_decls(&script.decls));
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
        DpllTSolver::new(
            cnf,
            &script.decls,
            &script.assertions,
            self.max_split_lemmas,
        )
        .solve(budget)
    }

    /// Checks validity of `conjecture` under `script` by refuting its negation.
    pub fn check_valid(
        &self,
        script: &SmtScript,
        conjecture: &Term,
        budget: &mut VerifyBudget,
    ) -> CheckSatResult {
        self.check_sat(&script.with_negated_conjecture(conjecture), budget)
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

fn charge_op(budget: &mut VerifyBudget) -> Result<(), UnknownReason> {
    budget.charge_ops(1).map_err(UnknownReason::BudgetExhausted)
}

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
            Self::BoolVar(n) => n.clone(),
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
            return id;
        }
        let id = self.atoms.len();
        self.atoms.push(atom.clone());
        self.atom_index.insert(atom, id);
        id
    }
    fn pos_atom(&mut self, atom: Atom) -> Result<Option<Literal>, UnknownReason> {
        Ok(Some(Literal::pos(self.intern_atom(atom))))
    }
    fn fresh_tseitin(&mut self) -> Literal {
        let id = self.next_tseitin;
        self.next_tseitin += 1;
        Literal::pos(self.intern_atom(Atom::Tseitin(id)))
    }
    fn force_false(&mut self) -> Literal {
        let lit = self.fresh_tseitin();
        self.clauses.push(vec![lit.invert()]);
        lit
    }

    fn encode_nary(
        &mut self,
        items: &[Term],
        is_and: bool,
        budget: &mut VerifyBudget,
    ) -> Result<Option<Literal>, UnknownReason> {
        let mut lits = Vec::with_capacity(items.len());
        for item in items {
            match self.encode_bool(item, budget)? {
                None if !is_and => return Ok(None),
                None => {}
                Some(lit) => lits.push(lit),
            }
        }
        Ok(match lits.as_slice() {
            [] if is_and => None,
            [] => Some(self.force_false()),
            [single] => Some(*single),
            many => {
                let gate = self.fresh_tseitin();
                let mut wide = Vec::with_capacity(many.len() + 1);
                wide.push(if is_and { gate } else { gate.invert() });
                for &lit in many {
                    if is_and {
                        self.clauses.push(vec![gate.invert(), lit]);
                        wide.push(lit.invert());
                    } else {
                        self.clauses.push(vec![lit.invert(), gate]);
                        wide.push(lit);
                    }
                }
                self.clauses.push(wide);
                Some(gate)
            }
        })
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
            Term::Ite(_, t, e) => self.is_bool_term(t) || self.is_bool_term(e),
            _ => false,
        }
    }

    fn assert_term(&mut self, term: &Term, budget: &mut VerifyBudget) -> Result<(), UnknownReason> {
        charge_op(budget)?;
        match lift_ite_in_bool(term, self.max_ite_lift_depth)? {
            Term::ConstBool(true) => Ok(()),
            Term::ConstBool(false) => {
                self.trivially_unsat = true;
                Ok(())
            }
            Term::And(items) => items.iter().try_for_each(|i| self.assert_term(i, budget)),
            other => {
                if let Some(lit) = self.encode_bool(&other, budget)? {
                    self.clauses.push(vec![lit]);
                }
                Ok(())
            }
        }
    }

    fn encode_bool(
        &mut self,
        term: &Term,
        budget: &mut VerifyBudget,
    ) -> Result<Option<Literal>, UnknownReason> {
        charge_op(budget)?;
        match term {
            Term::ConstBool(true) => Ok(None),
            Term::ConstBool(false) => Ok(Some(self.force_false())),
            Term::Var(n) => self.pos_atom(Atom::BoolVar(n.clone())),
            Term::Not(a) => Ok(Some(
                self.encode_bool(a, budget)?
                    .map_or_else(|| self.force_false(), Literal::invert),
            )),
            Term::Implies(a, b) => self.encode_bool(
                &Term::or(vec![Term::not((**a).clone()), (**b).clone()]),
                budget,
            ),
            Term::And(items) => self.encode_nary(items, true, budget),
            Term::Or(items) => self.encode_nary(items, false, budget),
            Term::Ite(c, t, e) => self.encode_bool(
                &Term::and(vec![
                    Term::implies((**c).clone(), (**t).clone()),
                    Term::implies(Term::not((**c).clone()), (**e).clone()),
                ]),
                budget,
            ),
            Term::Eq(a, b) if self.is_bool_term(a) || self.is_bool_term(b) => self.encode_bool(
                &Term::and(vec![
                    Term::implies((**a).clone(), (**b).clone()),
                    Term::implies((**b).clone(), (**a).clone()),
                ]),
                budget,
            ),
            Term::Eq(a, b) => self.pos_atom(Atom::Eq((**a).clone(), (**b).clone())),
            Term::Lt(a, b) => self.pos_atom(Atom::Lt((**a).clone(), (**b).clone())),
            Term::Le(a, b) => self.pos_atom(Atom::Le((**a).clone(), (**b).clone())),
            other => self.pos_atom(Atom::Opaque(other.clone())),
        }
    }
}

fn lift_ite_in_bool(term: &Term, depth: usize) -> Result<Term, UnknownReason> {
    match term {
        Term::Not(a) => Ok(Term::not(lift_ite_in_bool(a, depth)?)),
        Term::And(xs) => Ok(Term::And(
            xs.iter()
                .map(|x| lift_ite_in_bool(x, depth))
                .collect::<Result<_, _>>()?,
        )),
        Term::Or(xs) => Ok(Term::Or(
            xs.iter()
                .map(|x| lift_ite_in_bool(x, depth))
                .collect::<Result<_, _>>()?,
        )),
        Term::Implies(a, b) => Ok(Term::implies(
            lift_ite_in_bool(a, depth)?,
            lift_ite_in_bool(b, depth)?,
        )),
        Term::Ite(c, t, e) => Ok(Term::ite(
            lift_ite_in_bool(c, depth)?,
            lift_ite_in_bool(t, depth)?,
            lift_ite_in_bool(e, depth)?,
        )),
        Term::Eq(a, b) => lift_ite_in_binary_pred(a, b, Term::eq, depth),
        Term::Lt(a, b) => lift_ite_in_binary_pred(a, b, Term::lt, depth),
        Term::Le(a, b) => lift_ite_in_binary_pred(a, b, Term::le, depth),
        other => Ok(other.clone()),
    }
}

fn lift_ite_in_binary_pred<F: Fn(Term, Term) -> Term + Copy>(
    lhs: &Term,
    rhs: &Term,
    build: F,
    depth: usize,
) -> Result<Term, UnknownReason> {
    let split = extract_first_ite(lhs)
        .map(|(c, t, e)| (c, (t, rhs.clone()), (e, rhs.clone())))
        .or_else(|| {
            extract_first_ite(rhs).map(|(c, t, e)| (c, (lhs.clone(), t), (lhs.clone(), e)))
        });
    if let Some((cond, (tl, tr), (el, er))) = split {
        if depth == 0 {
            return Err(UnknownReason::IncompleteTheory);
        }
        return Ok(Term::ite(
            lift_ite_in_bool(&cond, depth - 1)?,
            lift_ite_in_binary_pred(&tl, &tr, build, depth - 1)?,
            lift_ite_in_binary_pred(&el, &er, build, depth - 1)?,
        ));
    }
    Ok(build(lhs.clone(), rhs.clone()))
}

fn extract_ite_args(args: &[&Term], build: impl Fn(&[Term]) -> Term) -> Option<(Term, Term, Term)> {
    args.iter().enumerate().find_map(|(idx, &arg)| {
        let (c, t, e) = extract_first_ite(arg)?;
        let mut ts: Vec<Term> = args.iter().map(|&x| x.clone()).collect();
        let mut es = ts.clone();
        ts[idx] = t;
        es[idx] = e;
        Some((c, build(&ts), build(&es)))
    })
}

fn extract_first_ite(term: &Term) -> Option<(Term, Term, Term)> {
    match term {
        Term::Ite(c, t, e) => Some(((**c).clone(), (**t).clone(), (**e).clone())),
        Term::Add(xs) => {
            let refs: Vec<&Term> = xs.iter().collect();
            extract_ite_args(&refs, |s| Term::Add(s.to_vec()))
        }
        Term::Sub(a, b) => extract_ite_args(&[a, b], |s| Term::sub(s[0].clone(), s[1].clone())),
        Term::Mul(a, b) => extract_ite_args(&[a, b], |s| Term::mul(s[0].clone(), s[1].clone())),
        Term::Select(a, i) => {
            extract_ite_args(&[a, i], |s| Term::select(s[0].clone(), s[1].clone()))
        }
        Term::Store(a, i, v) => extract_ite_args(&[a, i, v], |s| {
            Term::store(s[0].clone(), s[1].clone(), s[2].clone())
        }),
        _ => None,
    }
}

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
                (!decls.get(name).is_some_and(|s| !matches!(s, Sort::Int))).then(|| Self {
                    constant: 0,
                    coeffs: BTreeMap::from([(name.clone(), 1)]),
                })
            }
            Term::Add(items) => {
                let mut acc = Self::default();
                for item in items {
                    acc.add_assign(&Self::from_term(item, decls)?)?;
                }
                Some(acc)
            }
            Term::Sub(a, b) => Self::diff_le_zero(a, b, 0, decls),
            Term::Mul(a, b) => {
                let (l, r) = (Self::from_term(a, decls)?, Self::from_term(b, decls)?);
                let (mut scaled, factor) = if l.coeffs.is_empty() {
                    (r, l.constant)
                } else if r.coeffs.is_empty() {
                    (l, r.constant)
                } else {
                    return None;
                };
                scaled.scale(factor)?;
                Some(scaled)
            }
            _ => None,
        }
    }

    fn diff_le_zero(
        lhs: &Term,
        rhs: &Term,
        offset: i128,
        decls: &BTreeMap<String, Sort>,
    ) -> Option<Self> {
        let (mut l, mut r) = (Self::from_term(lhs, decls)?, Self::from_term(rhs, decls)?);
        r.scale(-1)?;
        l.add_assign(&r)?;
        l.constant = l.constant.checked_add(offset)?;
        Some(l)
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
        let (ra, rb) = (self.find(a), self.find(b));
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
        loop {
            charge_op(budget)?;
            let mut changed = false;
            let mut sig_map: BTreeMap<(u8, Vec<usize>), usize> = BTreeMap::new();
            for id in 0..self.terms.len() {
                if let Some(key) = self.signature(id) {
                    if let Some(&prev) = sig_map.get(&key) {
                        changed |= self.union(prev, id);
                    } else {
                        sig_map.insert(key, id);
                    }
                }
            }
            if !changed {
                return Ok(());
            }
        }
    }

    fn find_terms(&mut self, terms: &[&Term]) -> Vec<usize> {
        terms.iter().map(|t| self.find(self.term_ids[*t])).collect()
    }

    fn signature(&mut self, id: usize) -> Option<(u8, Vec<usize>)> {
        match self.terms[id].clone() {
            Term::Select(a, i) => Some((1, self.find_terms(&[&a, &i]))),
            Term::Store(a, i, v) => Some((2, self.find_terms(&[&a, &i, &v]))),
            Term::Add(xs) => Some((3, xs.iter().map(|x| self.find(self.term_ids[x])).collect())),
            Term::Sub(a, b) => Some((4, self.find_terms(&[&a, &b]))),
            Term::Mul(a, b) => Some((5, self.find_terms(&[&a, &b]))),
            Term::Ite(c, t, e) => Some((6, self.find_terms(&[&c, &t, &e]))),
            _ => None,
        }
    }

    fn check_constant_conflict(&mut self) -> Option<String> {
        let (mut ints, mut bools) = (BTreeMap::new(), BTreeMap::new());
        for id in 0..self.terms.len() {
            let root = self.find(id);
            let conflict = match self.terms[id] {
                Term::ConstInt(v) => insert_const_class(&mut ints, root, v),
                Term::ConstBool(b) => insert_const_class(&mut bools, root, b),
                _ => None,
            };
            if conflict.is_some() {
                return conflict;
            }
        }
        None
    }
}

fn insert_const_class<T: Copy + Eq + std::fmt::Display>(
    map: &mut BTreeMap<usize, T>,
    root: usize,
    val: T,
) -> Option<String> {
    if let Some(&prev) = map.get(&root) {
        if prev != val {
            return Some(format!("congruence equated {prev} and {val}"));
        }
    } else {
        map.insert(root, val);
    }
    None
}

enum TheoryVerdict {
    Consistent {
        int_values: BTreeMap<String, i64>,
        incomplete: bool,
    },
    Conflict(ProofStep),
    NeedIntDiseqSplit(Term, Term),
}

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
            Ok(None) if self.encountered_incomplete => {
                if let Some(model) =
                    try_sound_small_model_witness(self.decls, self.original_assertions)
                {
                    CheckSatResult::Sat(model)
                } else {
                    CheckSatResult::Unknown(UnknownReason::IncompleteTheory)
                }
            }
            Ok(None) => CheckSatResult::Unsat(self.proof_trace.clone()),
            Err(reason) => CheckSatResult::Unknown(reason),
        }
    }

    fn eval_lit(&self, lit: Literal) -> Option<bool> {
        self.assignment[lit.atom].map(|v| if lit.negated { !v } else { v })
    }

    fn scan_clause(&self, clause: &[Literal]) -> Option<(usize, Option<Literal>)> {
        let (mut count, mut first) = (0usize, None);
        for &lit in clause {
            match self.eval_lit(lit) {
                Some(true) => return None,
                Some(false) => {}
                None => {
                    count += 1;
                    first = first.or(Some(lit));
                }
            }
        }
        Some((count, first))
    }

    fn close_branch(&mut self, step: ProofStep, saved: Vec<Option<bool>>) -> Option<Model> {
        self.proof_trace.steps.push(step);
        self.proof_trace.branches_closed += 1;
        self.assignment = saved;
        None
    }

    fn search(&mut self, budget: &mut VerifyBudget) -> Result<Option<Model>, UnknownReason> {
        charge_op(budget)?;
        let saved = self.assignment.clone();

        loop {
            let mut propagated = false;
            for clause_idx in 0..self.cnf.clauses.len() {
                charge_op(budget)?;
                let Some((unassigned_count, first_lit)) =
                    self.scan_clause(&self.cnf.clauses[clause_idx])
                else {
                    continue;
                };
                if unassigned_count == 0 {
                    return Ok(self.close_branch(
                        ProofStep::PropositionalConflict {
                            clause_index: clause_idx,
                        },
                        saved,
                    ));
                }
                if unassigned_count == 1
                    && let Some(lit) = first_lit
                {
                    let value = !lit.negated;
                    self.assignment[lit.atom] = Some(value);
                    self.proof_trace.steps.push(ProofStep::UnitPropagation {
                        atom: self.cnf.atoms[lit.atom].label(),
                        value,
                    });
                    propagated = true;
                }
            }
            if !propagated {
                break;
            }
        }

        match self.check_theory(budget)? {
            TheoryVerdict::Conflict(step) => Ok(self.close_branch(step, saved)),
            TheoryVerdict::NeedIntDiseqSplit(lhs, rhs) => {
                let eq_id = self.cnf.intern_atom(Atom::Eq(lhs.clone(), rhs.clone()));
                let lt_id = self.cnf.intern_atom(Atom::Lt(lhs.clone(), rhs.clone()));
                let gt_id = self.cnf.intern_atom(Atom::Lt(rhs, lhs));
                self.assignment.resize(self.cnf.atoms.len(), None);
                self.cnf.clauses.push(vec![
                    Literal::pos(eq_id),
                    Literal::pos(lt_id),
                    Literal::pos(gt_id),
                ]);
                let res = self.search(budget)?;
                if res.is_some() {
                    return Ok(res);
                }
                self.assignment = saved;
                Ok(None)
            }
            TheoryVerdict::Consistent {
                int_values,
                incomplete,
            } => {
                if let Some(atom_id) = self.pick_branch_atom() {
                    for value in [true, false] {
                        self.proof_trace.steps.push(ProofStep::CaseSplit {
                            atom: self.cnf.atoms[atom_id].label(),
                            value,
                        });
                        let before = self.assignment.clone();
                        self.assignment[atom_id] = Some(value);
                        if let Some(model) = self.search(budget)? {
                            return Ok(Some(model));
                        }
                        self.assignment = before;
                    }
                    self.assignment = saved;
                    return Ok(None);
                }
                let mut model = default_model_for_decls(self.decls);
                for (idx, atom) in self.cnf.atoms.iter().enumerate() {
                    if let Atom::BoolVar(name) = atom {
                        model
                            .bools
                            .insert(name.clone(), self.assignment[idx].unwrap_or(false));
                    }
                }
                for (name, &val) in &int_values {
                    model.ints.insert(name.clone(), val);
                }
                if model.verifies_all(self.original_assertions) {
                    return Ok(Some(model));
                }
                if incomplete || !self.original_assertions.is_empty() {
                    self.encountered_incomplete = true;
                }
                self.assignment = saved;
                Ok(None)
            }
        }
    }

    fn pick_branch_atom(&self) -> Option<usize> {
        self.cnf
            .clauses
            .iter()
            .find_map(|c| self.scan_clause(c).and_then(|(_, lit)| lit.map(|l| l.atom)))
    }

    fn check_theory(&mut self, budget: &mut VerifyBudget) -> Result<TheoryVerdict, UnknownReason> {
        let (mut euf, mut disequalities, mut linear_le_zero, mut incomplete) =
            (CongruenceClosure::new(), Vec::new(), Vec::new(), false);

        for (idx, val_opt) in self.assignment.iter().enumerate() {
            let Some(val) = *val_opt else { continue };
            charge_op(budget)?;
            match &self.cnf.atoms[idx] {
                Atom::BoolVar(_) | Atom::Tseitin(_) => {}
                Atom::Opaque(_) => incomplete = true,
                Atom::Eq(lhs, rhs) => {
                    let (lid, rid) = (euf.intern(lhs), euf.intern(rhs));
                    if val {
                        euf.union(lid, rid);
                        if let Some(d1) = LinearExpr::diff_le_zero(lhs, rhs, 0, self.decls) {
                            let mut d2 = d1.clone();
                            if d2.scale(-1).is_some() {
                                linear_le_zero.push(d1);
                                linear_le_zero.push(d2);
                            }
                        }
                    } else {
                        disequalities.push((lhs.clone(), rhs.clone()));
                    }
                }
                Atom::Lt(lhs, rhs) | Atom::Le(lhs, rhs) => {
                    let is_lt = matches!(self.cnf.atoms[idx], Atom::Lt(_, _));
                    let (a, b, off) = if val {
                        (lhs, rhs, i128::from(is_lt))
                    } else {
                        (rhs, lhs, i128::from(!is_lt))
                    };
                    if let Some(expr) = LinearExpr::diff_le_zero(a, b, off, self.decls) {
                        linear_le_zero.push(expr);
                    } else {
                        incomplete = true;
                    }
                }
            }
        }

        euf.close_congruence(budget)?;
        if let Some(detail) = euf.check_constant_conflict() {
            return Ok(TheoryVerdict::Conflict(ProofStep::CongruenceConflict {
                detail,
            }));
        }
        for (lhs, rhs) in &disequalities {
            let (lid, rid) = (euf.intern(lhs), euf.intern(rhs));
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

        let (mut var_ids, mut id_vars, mut edges, mut general_linear) =
            (BTreeMap::new(), Vec::new(), Vec::new(), Vec::new());
        let mut get_var_id = |name: &str| -> usize {
            if let Some(&id) = var_ids.get(name) {
                return id;
            }
            let id = id_vars.len() + 1;
            var_ids.insert(name.to_owned(), id);
            id_vars.push(name.to_owned());
            id
        };
        for expr in &linear_le_zero {
            match expr.coeffs.len() {
                0 if expr.constant > 0 => {
                    return Ok(TheoryVerdict::Conflict(ProofStep::ConstantConflict {
                        detail: format!("arithmetic contradiction: {} <= 0", expr.constant),
                    }));
                }
                0 => {}
                1 => {
                    let (var, &c) = expr.coeffs.iter().next().expect("len == 1");
                    let vid = get_var_id(var);
                    edges.push(if c > 0 {
                        (0, vid, (-expr.constant).div_euclid(c))
                    } else {
                        (vid, 0, (-expr.constant).div_euclid(-c))
                    });
                }
                2 => {
                    let mut it = expr.coeffs.iter();
                    let ((v1, &c1), (v2, &c2)) =
                        (it.next().expect("len == 2"), it.next().expect("len == 2"));
                    if c1 == -c2 {
                        let (id1, id2) = (get_var_id(v1), get_var_id(v2));
                        edges.push(if c1 > 0 {
                            (id2, id1, (-expr.constant).div_euclid(c1))
                        } else {
                            (id1, id2, (-expr.constant).div_euclid(c2))
                        });
                    } else {
                        general_linear.push(expr.clone());
                    }
                }
                _ => general_linear.push(expr.clone()),
            }
        }

        let num_nodes = id_vars.len() + 1;
        let mut dist = vec![0i128; num_nodes];
        for _ in 0..num_nodes.saturating_sub(1) {
            let mut relaxed = false;
            for &(u, v, w) in &edges {
                charge_op(budget)?;
                if let Some(cand) = dist[u].checked_add(w)
                    && cand < dist[v]
                {
                    dist[v] = cand;
                    relaxed = true;
                }
            }
            if !relaxed {
                break;
            }
        }
        for &(u, v, w) in &edges {
            charge_op(budget)?;
            if let Some(cand) = dist[u].checked_add(w)
                && cand < dist[v]
            {
                return Ok(TheoryVerdict::Conflict(ProofStep::DiffNegativeCycle {
                    cycle_weight: cand.saturating_sub(dist[v]),
                    edge_count: edges.len(),
                }));
            }
        }

        if !general_linear.is_empty() {
            let ub = bellman_ford_bounds(num_nodes, &edges, false, budget)?;
            let lb: Vec<Option<i128>> = bellman_ford_bounds(num_nodes, &edges, true, budget)?
                .into_iter()
                .map(|o| o.and_then(i128::checked_neg))
                .collect();
            for expr in &general_linear {
                let mut min_sum = Some(expr.constant);
                for (var, &coeff) in &expr.coeffs {
                    let Some(&vid) = var_ids.get(var) else {
                        min_sum = None;
                        break;
                    };
                    let bound = if coeff > 0 { lb[vid] } else { ub[vid] };
                    min_sum = min_sum
                        .zip(bound.and_then(|b| b.checked_mul(coeff)))
                        .and_then(|(a, t)| a.checked_add(t));
                }
                if let Some(min_value) = min_sum
                    && min_value > 0
                {
                    return Ok(TheoryVerdict::Conflict(ProofStep::IntervalConflict {
                        min_value,
                    }));
                }
            }
        }

        if self.split_lemmas_added < self.max_split_lemmas {
            for (lhs, rhs) in &disequalities {
                if LinearExpr::from_term(lhs, self.decls).is_some()
                    && LinearExpr::from_term(rhs, self.decls).is_some()
                {
                    let key = (lhs.clone(), rhs.clone());
                    if self.seen_diseq_splits.insert(key) {
                        self.split_lemmas_added += 1;
                        return Ok(TheoryVerdict::NeedIntDiseqSplit(lhs.clone(), rhs.clone()));
                    }
                }
            }
        } else if !disequalities.is_empty() {
            incomplete = true;
        }

        let mut int_values = BTreeMap::new();
        for (idx, var_name) in id_vars.iter().enumerate() {
            if let Ok(narrow) = i64::try_from(dist[idx + 1].saturating_sub(dist[0])) {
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

fn bellman_ford_bounds(
    num_nodes: usize,
    edges: &[(usize, usize, i128)],
    reversed: bool,
    budget: &mut VerifyBudget,
) -> Result<Vec<Option<i128>>, UnknownReason> {
    let mut dist = vec![None; num_nodes];
    dist[0] = Some(0i128);
    for _ in 0..num_nodes.saturating_sub(1) {
        let mut changed = false;
        for &(u, v, w) in edges {
            charge_op(budget)?;
            let (src, dst) = if reversed { (v, u) } else { (u, v) };
            if let Some(ds) = dist[src]
                && let Some(cand) = ds.checked_add(w)
                && dist[dst].is_none_or(|cur| cand < cur)
            {
                dist[dst] = Some(cand);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    Ok(dist)
}

/// Fixed-degree `d` potential in the binomial basis: `Φ(n) = Σ_{k=0..=d} q_k * C(n, k)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AaraBinomialPotential {
    pub coeffs: Vec<i128>,
}

impl AaraBinomialPotential {
    /// Constructs an AARA binomial potential from its non-negative basis coefficients.
    #[must_use]
    pub fn new(coeffs: Vec<i128>) -> Self {
        Self { coeffs }
    }
    /// Returns the polynomial degree `d` of this binomial potential.
    #[must_use]
    pub fn degree(&self) -> usize {
        self.coeffs.len().saturating_sub(1)
    }
    /// Returns `true` iff all potential coefficients are present and non-negative.
    #[must_use]
    pub fn is_non_negative(&self) -> bool {
        !self.coeffs.is_empty() && self.coeffs.iter().all(|&q| q >= 0)
    }
    /// Evaluates `Φ(n)` using checked `i128` arithmetic, returning `None` on negative `n` or overflow.
    #[must_use]
    pub fn eval(&self, n: i128) -> Option<i128> {
        if n < 0 {
            return None;
        }
        self.coeffs
            .iter()
            .enumerate()
            .try_fold(0i128, |acc, (k, &q)| {
                acc.checked_add(q.checked_mul(binomial_i128(n, k)?)?)
            })
    }
    /// Applies the Pascal identity shift `Φ(n + 1)` in the binomial basis, returning `None` on overflow.
    #[must_use]
    pub fn shift_one(&self) -> Option<Self> {
        let coeffs = (0..self.coeffs.len())
            .map(|k| {
                self.coeffs
                    .get(k + 1)
                    .map_or(Some(self.coeffs[k]), |&hi| self.coeffs[k].checked_add(hi))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { coeffs })
    }
    /// Applies `delta` consecutive Pascal identity shifts `Φ(n + delta)`.
    #[must_use]
    pub fn shift_by(&self, delta: u32) -> Option<Self> {
        let mut cur = self.clone();
        for _ in 0..delta {
            cur = cur.shift_one()?;
        }
        Some(cur)
    }
}

/// Resource/fuel conservation constraint for `n -> n' = n - size_delta` (`n >= min_size`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AaraCostConstraint {
    pub label: String,
    pub min_size: u32,
    pub size_delta: u32,
    pub step_cost: i128,
    pub step_cost_poly: Vec<i128>,
    pub preserves_potential: bool,
}

impl AaraCostConstraint {
    /// Constructs a base-case cost constraint at size `0`.
    #[must_use]
    pub fn base(label: impl Into<String>, step_cost: i128) -> Self {
        Self {
            label: label.into(),
            min_size: 0,
            size_delta: 0,
            step_cost,
            step_cost_poly: Vec::new(),
            preserves_potential: false,
        }
    }
    /// Constructs an inductive step cost constraint with constant `step_cost`.
    #[must_use]
    pub fn step(label: impl Into<String>, min_size: u32, size_delta: u32, step_cost: i128) -> Self {
        Self::poly_step(label, min_size, size_delta, step_cost, Vec::new())
    }
    /// Constructs an inductive step cost constraint with polynomial step cost coefficients.
    #[must_use]
    pub fn poly_step(
        label: impl Into<String>,
        min_size: u32,
        size_delta: u32,
        step_cost: i128,
        step_cost_poly: Vec<i128>,
    ) -> Self {
        Self {
            label: label.into(),
            min_size,
            size_delta,
            step_cost,
            step_cost_poly,
            preserves_potential: true,
        }
    }
}

/// Lossless LP-style conservation certificate for a fixed-degree `d` AARA potential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AaraCostCertificate {
    pub degree: usize,
    pub potential: AaraBinomialPotential,
    pub verified: bool,
    pub constraint_slacks: Vec<(String, Vec<i128>)>,
    pub violation: Option<String>,
}

/// Verifies exact fixed-degree `d` AARA binomial-basis cost conservation
/// `Φ(n) >= step_cost(n') + Φ(n')` using lossless `i128` Pascal identity shifts.
#[must_use]
pub fn verify_aara_binomial_cost_bound(
    potential: &AaraBinomialPotential,
    constraints: &[AaraCostConstraint],
) -> AaraCostCertificate {
    let mut cert = AaraCostCertificate {
        degree: potential.degree(),
        potential: potential.clone(),
        verified: true,
        constraint_slacks: Vec::with_capacity(constraints.len()),
        violation: None,
    };
    if !potential.is_non_negative() {
        cert.verified = false;
        cert.violation = Some(String::from(
            "potential coefficients must be non-empty and non-negative (q_k >= 0)",
        ));
        return cert;
    }
    for c in constraints {
        match eval_aara_constraint_slacks(potential, c) {
            Ok(slacks) => {
                if let Some((k, &neg)) = slacks.iter().enumerate().find(|(_, s)| **s < 0) {
                    cert.verified = false;
                    cert.violation.get_or_insert_with(|| {
                        format!(
                            "constraint '{}': under-provisioned at basis k={k} (slack={neg})",
                            c.label
                        )
                    });
                }
                cert.constraint_slacks.push((c.label.clone(), slacks));
            }
            Err(msg) => {
                cert.verified = false;
                cert.violation.get_or_insert(msg);
                cert.constraint_slacks.push((c.label.clone(), Vec::new()));
            }
        }
    }
    cert
}

fn eval_aara_constraint_slacks(
    potential: &AaraBinomialPotential,
    c: &AaraCostConstraint,
) -> Result<Vec<i128>, String> {
    let err = |msg: &str| format!("constraint '{}': {msg}", c.label);
    let post_min = c.min_size.checked_sub(c.size_delta).ok_or_else(|| {
        format!(
            "constraint '{}': size_delta {} exceeds min_size {}",
            c.label, c.size_delta, c.min_size
        )
    })?;
    let pre = potential
        .shift_by(c.min_size)
        .ok_or_else(|| err("pre-potential overflow"))?;
    let post = if c.preserves_potential {
        potential
            .shift_by(post_min)
            .ok_or_else(|| err("post-potential overflow"))?
            .coeffs
    } else {
        Vec::new()
    };
    let cost = if c.step_cost_poly.is_empty() {
        vec![c.step_cost]
    } else {
        let mut s = AaraBinomialPotential::new(c.step_cost_poly.clone())
            .shift_by(post_min)
            .ok_or_else(|| err("step_cost_poly overflow"))?;
        s.coeffs[0] = s.coeffs[0]
            .checked_add(c.step_cost)
            .ok_or_else(|| err("step_cost overflow"))?;
        s.coeffs
    };
    let len = pre.coeffs.len().max(post.len()).max(cost.len());
    (0..len)
        .map(|k| {
            let (p, q, r) = (
                pre.coeffs.get(k).copied().unwrap_or(0),
                post.get(k).copied().unwrap_or(0),
                cost.get(k).copied().unwrap_or(0),
            );
            p.checked_sub(q)
                .and_then(|d| d.checked_sub(r))
                .ok_or_else(|| err("slack overflow"))
        })
        .collect()
}

const fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    (a, b) = (a.abs(), b.abs());
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn binomial_i128(n: i128, k: usize) -> Option<i128> {
    if n < 0 {
        return None;
    }
    if k == 0 {
        return Some(1);
    }
    let k_i128 = i128::try_from(k).ok()?;
    if k_i128 > n {
        return Some(0);
    }
    let mut acc = 1i128;
    for i in 1..=k_i128 {
        let g = gcd_i128(acc, i);
        acc = (acc / g).checked_mul((n - i + 1) / (i / g))?;
    }
    Some(acc)
}

/// Kind of `.gift` source contract clause lowered into a verification obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContractClauseKind {
    Always,
    Keep,
    Never,
    Require,
    Ensure,
}

/// Concrete verification obligation lowered from a `.gift` source contract clause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractObligation {
    pub kind: ContractClauseKind,
    pub line: usize,
    pub label: Option<String>,
    pub raw_expr: String,
    pub premise: Term,
    pub goal: Term,
    pub vars: BTreeMap<String, Sort>,
}

/// Dual-witness anti-tautology certificate proving both:
/// 1. `w_sat_model`: premise `P` is satisfiable (non-vacuous; blocks ex falso quodlibet).
/// 2. `w_viol_model`: goal negation `!G` is satisfiable (non-tautological; blocks `true` goals).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntiTautologyWitness {
    pub w_sat_model: String,
    pub w_viol_model: String,
    pub non_vacuous: bool,
}

/// Lower all `always`, `keep`, `never`, `require`, and `ensure` contract clauses in `.gift`
/// source text into concrete [`ContractObligation`] items with 1-based source line numbers.
///
/// Function/block `require` clauses accumulate as active premises for subsequent `ensure`
/// clauses in the same brace scope, and `P ==> G` / `P => G` splits explicit premises.
#[must_use]
pub fn lower_module_contracts_to_obligations(source: &str) -> Vec<ContractObligation> {
    let mut obligations = Vec::new();
    let mut active_requires: Vec<(usize, Vec<Term>, BTreeMap<String, Sort>)> = Vec::new();
    let mut brace_depth: usize = 0;
    let mut in_block_comment = false;

    for (zero_idx, raw_line) in source.lines().enumerate() {
        let line_no = zero_idx + 1;
        let cleaned = strip_comments(raw_line, &mut in_block_comment);
        let trimmed = cleaned.trim();

        let open_braces = cleaned.bytes().filter(|&b| b == b'{').count();
        let close_braces = cleaned.bytes().filter(|&b| b == b'}').count();

        if !trimmed.is_empty()
            && let Some((kind, rest)) = match_contract_keyword(trimmed)
        {
            let (label, expr_body) = split_optional_label(rest);
            let expr_clean = expr_body
                .trim()
                .trim_end_matches('{')
                .trim_end_matches(';')
                .trim();
            if !expr_clean.is_empty() {
                let mut vars = BTreeMap::new();
                let (mut premise, mut goal) = parse_contract_implication(expr_clean, &mut vars);
                if kind == ContractClauseKind::Never {
                    goal = Term::not(goal);
                }
                if kind == ContractClauseKind::Require {
                    let req_term = if matches!(premise, Term::ConstBool(true)) {
                        goal.clone()
                    } else {
                        Term::implies(premise.clone(), goal.clone())
                    };
                    active_requires.push((brace_depth, vec![req_term], vars.clone()));
                } else if kind == ContractClauseKind::Ensure {
                    let mut req_terms = Vec::new();
                    for (scope_depth, terms, req_vars) in &active_requires {
                        if *scope_depth <= brace_depth {
                            req_terms.extend(terms.iter().cloned());
                            for (k, v) in req_vars {
                                vars.entry(k.clone()).or_insert(v.clone());
                            }
                        }
                    }
                    if !req_terms.is_empty() {
                        if !matches!(premise, Term::ConstBool(true)) {
                            req_terms.push(premise);
                        }
                        premise = if req_terms.len() == 1 {
                            req_terms
                                .into_iter()
                                .next()
                                .unwrap_or(Term::ConstBool(true))
                        } else {
                            Term::and(req_terms)
                        };
                    }
                }

                obligations.push(ContractObligation {
                    kind,
                    line: line_no,
                    label,
                    raw_expr: expr_clean.to_string(),
                    premise,
                    goal,
                    vars,
                });
            }
        }

        brace_depth = brace_depth
            .saturating_add(open_braces)
            .saturating_sub(close_braces);
        active_requires.retain(|(d, _, _)| *d <= brace_depth);
        if close_braces > 0 && brace_depth == 0 {
            active_requires.clear();
        }
    }

    obligations
}

/// Run the dual-witness anti-tautology check (`SAT(P)` and `SAT(!G)`) against `obligation`.
///
/// - If `P` is unsatisfiable (vacuous premise), `w_sat_model` is empty and `non_vacuous` is `false`.
/// - If `!G` is unsatisfiable (trivial tautology), `w_viol_model` is empty and `non_vacuous` is `false`.
pub fn check_non_vacuity(
    obligation: &ContractObligation,
    budget: &mut VerifyBudget,
) -> AntiTautologyWitness {
    let engine = BuiltinDecisionEngine::new();
    let mut all_vars = obligation.vars.clone();
    collect_free_vars(&obligation.premise, Sort::Int, &mut all_vars);
    collect_free_vars(&obligation.goal, Sort::Int, &mut all_vars);

    let mut sat_script = SmtScript::new(SmtLogic::QfLia);
    for (name, sort) in &all_vars {
        sat_script.declare_const(name.clone(), sort.clone());
    }
    sat_script.assert(obligation.premise.clone());
    let w_sat_model = match engine.check_sat(&sat_script, budget) {
        CheckSatResult::Sat(model) => model.summary(),
        CheckSatResult::Unsat(_) | CheckSatResult::Unknown(_) => String::new(),
    };

    let mut viol_script = SmtScript::new(SmtLogic::QfLia);
    for (name, sort) in &all_vars {
        viol_script.declare_const(name.clone(), sort.clone());
    }
    viol_script.assert(Term::not(obligation.goal.clone()));
    let w_viol_model = match engine.check_sat(&viol_script, budget) {
        CheckSatResult::Sat(model) => model.summary(),
        CheckSatResult::Unsat(_) | CheckSatResult::Unknown(_) => String::new(),
    };

    let non_vacuous = !w_sat_model.is_empty() && !w_viol_model.is_empty();
    AntiTautologyWitness {
        w_sat_model,
        w_viol_model,
        non_vacuous,
    }
}

/// Fail-closed wrapper around [`check_non_vacuity`] returning `Err` when either witness fails.
///
/// # Errors
///
/// Returns an error if the premise is unsatisfiable (`SAT(P)` failed) or the goal is a
/// trivial tautology (`SAT(!G)` failed).
pub fn verify_non_vacuous(
    obligation: &ContractObligation,
    budget: &mut VerifyBudget,
) -> Result<AntiTautologyWitness, String> {
    let witness = check_non_vacuity(obligation, budget);
    if witness.w_sat_model.is_empty() {
        return Err(format!(
            "line {}: vacuous contract premise `{}` (SAT(P) failed)",
            obligation.line, obligation.raw_expr
        ));
    }
    if witness.w_viol_model.is_empty() {
        return Err(format!(
            "line {}: trivial tautology in contract goal `{}` (SAT(!G) failed)",
            obligation.line, obligation.raw_expr
        ));
    }
    Ok(witness)
}

fn strip_comments(line: &str, in_block: &mut bool) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        if *in_block {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                *in_block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if !in_str && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if !in_str && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            *in_block = true;
            i += 2;
            continue;
        }
        if bytes[i] == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
            in_str = !in_str;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn match_contract_keyword(trimmed: &str) -> Option<(ContractClauseKind, &str)> {
    const KEYWORDS: &[(&str, ContractClauseKind)] = &[
        ("always", ContractClauseKind::Always),
        ("keep", ContractClauseKind::Keep),
        ("never", ContractClauseKind::Never),
        ("require", ContractClauseKind::Require),
        ("ensure", ContractClauseKind::Ensure),
    ];
    for &(kw, kind) in KEYWORDS {
        if let Some(rest) = trimmed.strip_prefix(kw)
            && rest.chars().next().is_some_and(char::is_whitespace)
        {
            return Some((kind, rest.trim_start()));
        }
    }
    None
}

fn split_optional_label(rest: &str) -> (Option<String>, &str) {
    let s = rest.trim_start();
    if let Some(after_quote) = s.strip_prefix('"')
        && let Some(end_quote) = after_quote.find('"')
    {
        let label = &after_quote[..end_quote];
        let tail = after_quote[end_quote + 1..].trim_start();
        if let Some(expr) = tail.strip_prefix(':') {
            return (Some(label.to_string()), expr.trim_start());
        }
    }
    if let Some(colon_idx) = s.find(':') {
        let head = s[..colon_idx].trim();
        if !head.is_empty()
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return (Some(head.to_string()), s[colon_idx + 1..].trim_start());
        }
    }
    (None, s)
}

fn parse_contract_implication(expr: &str, vars: &mut BTreeMap<String, Sort>) -> (Term, Term) {
    if let Some((lhs, rhs)) = split_top_level_implies(expr) {
        let p = parse_contract_expr(lhs, vars);
        let g = parse_contract_expr(rhs, vars);
        (p, g)
    } else {
        (Term::ConstBool(true), parse_contract_expr(expr, vars))
    }
}

fn split_top_level_implies(expr: &str) -> Option<(&str, &str)> {
    let bytes = expr.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b'=' if depth == 0 => {
                if i + 2 < bytes.len() && bytes[i + 1] == b'=' && bytes[i + 2] == b'>' {
                    return Some((expr[..i].trim(), expr[i + 3..].trim()));
                }
                if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                    return Some((expr[..i].trim(), expr[i + 2..].trim()));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CToken {
    LParen,
    RParen,
    Not,
    And,
    Or,
    Implies,
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Int(i64),
    Bool(bool),
    Ident(String),
}

fn tokenize_contract_expr(src: &str) -> Vec<CToken> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let nxt = bytes.get(i + 1).copied().unwrap_or(0);
        let nxt2 = bytes.get(i + 2).copied().unwrap_or(0);
        match b {
            b'(' => {
                tokens.push(CToken::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(CToken::RParen);
                i += 1;
            }
            b'+' => {
                tokens.push(CToken::Plus);
                i += 1;
            }
            b'-' => {
                tokens.push(CToken::Minus);
                i += 1;
            }
            b'*' => {
                tokens.push(CToken::Star);
                i += 1;
            }
            b'&' if nxt == b'&' => {
                tokens.push(CToken::And);
                i += 2;
            }
            b'|' if nxt == b'|' => {
                tokens.push(CToken::Or);
                i += 2;
            }
            b'=' if nxt == b'=' && nxt2 == b'>' => {
                tokens.push(CToken::Implies);
                i += 3;
            }
            b'=' if nxt == b'>' => {
                tokens.push(CToken::Implies);
                i += 2;
            }
            b'=' if nxt == b'=' => {
                tokens.push(CToken::Eq);
                i += 2;
            }
            b'!' if nxt == b'=' => {
                tokens.push(CToken::Neq);
                i += 2;
            }
            b'!' => {
                tokens.push(CToken::Not);
                i += 1;
            }
            b'<' if nxt == b'=' => {
                tokens.push(CToken::Le);
                i += 2;
            }
            b'<' => {
                tokens.push(CToken::Lt);
                i += 1;
            }
            b'>' if nxt == b'=' => {
                tokens.push(CToken::Ge);
                i += 2;
            }
            b'>' => {
                tokens.push(CToken::Gt);
                i += 1;
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
                let num_str: String = src[start..i].chars().filter(|&ch| ch != '_').collect();
                let val = num_str.parse::<i64>().unwrap_or(0);
                tokens.push(CToken::Int(val));
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
                {
                    i += 1;
                }
                let word = &src[start..i];
                match word {
                    "true" => tokens.push(CToken::Bool(true)),
                    "false" => tokens.push(CToken::Bool(false)),
                    "and" => tokens.push(CToken::And),
                    "or" => tokens.push(CToken::Or),
                    "not" => tokens.push(CToken::Not),
                    _ => tokens.push(CToken::Ident(word.replace('.', "_"))),
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    tokens
}

struct ContractParser<'a> {
    tokens: &'a [CToken],
    pos: usize,
    vars: &'a mut BTreeMap<String, Sort>,
}

impl<'a> ContractParser<'a> {
    fn peek(&self) -> Option<&CToken> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<CToken> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_implies(&mut self) -> Term {
        let lhs = self.parse_or();
        if self.peek() == Some(&CToken::Implies) {
            self.next();
            let rhs = self.parse_implies();
            Term::implies(lhs, rhs)
        } else {
            lhs
        }
    }

    fn parse_or(&mut self) -> Term {
        let mut items = vec![self.parse_and()];
        while self.peek() == Some(&CToken::Or) {
            self.next();
            items.push(self.parse_and());
        }
        if items.len() == 1 {
            items.into_iter().next().unwrap_or(Term::ConstBool(true))
        } else {
            Term::or(items)
        }
    }

    fn parse_and(&mut self) -> Term {
        let mut items = vec![self.parse_cmp()];
        while self.peek() == Some(&CToken::And) {
            self.next();
            items.push(self.parse_cmp());
        }
        if items.len() == 1 {
            items.into_iter().next().unwrap_or(Term::ConstBool(true))
        } else {
            Term::and(items)
        }
    }

    fn parse_cmp(&mut self) -> Term {
        let lhs = self.parse_add();
        match self.peek() {
            Some(CToken::Eq) => {
                self.next();
                let rhs = self.parse_add();
                Term::eq(lhs, rhs)
            }
            Some(CToken::Neq) => {
                self.next();
                let rhs = self.parse_add();
                Term::neq(lhs, rhs)
            }
            Some(CToken::Lt) => {
                self.next();
                let rhs = self.parse_add();
                Term::lt(lhs, rhs)
            }
            Some(CToken::Le) => {
                self.next();
                let rhs = self.parse_add();
                Term::le(lhs, rhs)
            }
            Some(CToken::Gt) => {
                self.next();
                let rhs = self.parse_add();
                Term::gt(lhs, rhs)
            }
            Some(CToken::Ge) => {
                self.next();
                let rhs = self.parse_add();
                Term::ge(lhs, rhs)
            }
            _ => lhs,
        }
    }

    fn parse_add(&mut self) -> Term {
        let mut lhs = self.parse_mul();
        loop {
            match self.peek() {
                Some(CToken::Plus) => {
                    self.next();
                    let rhs = self.parse_mul();
                    lhs = Term::add(vec![lhs, rhs]);
                }
                Some(CToken::Minus) => {
                    self.next();
                    let rhs = self.parse_mul();
                    lhs = Term::sub(lhs, rhs);
                }
                _ => break,
            }
        }
        lhs
    }

    fn parse_mul(&mut self) -> Term {
        let mut lhs = self.parse_unary();
        while self.peek() == Some(&CToken::Star) {
            self.next();
            let rhs = self.parse_unary();
            lhs = Term::mul(lhs, rhs);
        }
        lhs
    }

    fn parse_unary(&mut self) -> Term {
        match self.peek() {
            Some(CToken::Not) => {
                self.next();
                let inner = self.parse_unary();
                Term::not(inner)
            }
            Some(CToken::Minus) => {
                self.next();
                let inner = self.parse_unary();
                match inner {
                    Term::ConstInt(v) => Term::ConstInt(v.saturating_neg()),
                    other => Term::sub(Term::ConstInt(0), other),
                }
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Term {
        match self.next() {
            Some(CToken::LParen) => {
                let inner = self.parse_implies();
                if self.peek() == Some(&CToken::RParen) {
                    self.next();
                }
                inner
            }
            Some(CToken::Int(v)) => Term::ConstInt(v),
            Some(CToken::Bool(b)) => Term::ConstBool(b),
            Some(CToken::Ident(name)) => {
                self.vars.entry(name.clone()).or_insert(Sort::Int);
                Term::Var(name)
            }
            _ => Term::ConstBool(true),
        }
    }
}

fn parse_contract_expr(expr: &str, vars: &mut BTreeMap<String, Sort>) -> Term {
    let tokens = tokenize_contract_expr(expr);
    if tokens.is_empty() {
        return Term::ConstBool(true);
    }
    let mut parser = ContractParser {
        tokens: &tokens,
        pos: 0,
        vars,
    };
    let term = parser.parse_implies();
    infer_bool_var_sorts(&term, vars);
    term
}

fn infer_bool_var_sorts(term: &Term, vars: &mut BTreeMap<String, Sort>) {
    match term {
        Term::Not(inner) => {
            if let Term::Var(name) = inner.as_ref() {
                vars.insert(name.clone(), Sort::Bool);
            } else {
                infer_bool_var_sorts(inner, vars);
            }
        }
        Term::And(items) | Term::Or(items) => {
            for item in items {
                if let Term::Var(name) = item {
                    vars.insert(name.clone(), Sort::Bool);
                } else {
                    infer_bool_var_sorts(item, vars);
                }
            }
        }
        Term::Implies(lhs, rhs) => {
            if let Term::Var(name) = lhs.as_ref() {
                vars.insert(name.clone(), Sort::Bool);
            } else {
                infer_bool_var_sorts(lhs, vars);
            }
            if let Term::Var(name) = rhs.as_ref() {
                vars.insert(name.clone(), Sort::Bool);
            } else {
                infer_bool_var_sorts(rhs, vars);
            }
        }
        _ => {}
    }
}

fn collect_free_vars(term: &Term, default_sort: Sort, vars: &mut BTreeMap<String, Sort>) {
    match term {
        Term::ConstBool(_) | Term::ConstInt(_) => {}
        Term::Var(name) => {
            vars.entry(name.clone()).or_insert(default_sort);
        }
        Term::Not(inner) => collect_free_vars(inner, Sort::Bool, vars),
        Term::And(items) | Term::Or(items) => {
            for item in items {
                collect_free_vars(item, Sort::Bool, vars);
            }
        }
        Term::Implies(a, b) => {
            collect_free_vars(a, Sort::Bool, vars);
            collect_free_vars(b, Sort::Bool, vars);
        }
        Term::Eq(a, b)
        | Term::Lt(a, b)
        | Term::Le(a, b)
        | Term::Sub(a, b)
        | Term::Mul(a, b)
        | Term::Select(a, b) => {
            collect_free_vars(a, Sort::Int, vars);
            collect_free_vars(b, Sort::Int, vars);
        }
        Term::Add(items) => {
            for item in items {
                collect_free_vars(item, Sort::Int, vars);
            }
        }
        Term::Ite(c, t, e) | Term::Store(c, t, e) => {
            collect_free_vars(c, default_sort.clone(), vars);
            collect_free_vars(t, default_sort.clone(), vars);
            collect_free_vars(e, default_sort, vars);
        }
    }
}

#[cfg(test)]
#[path = "smtlib_tests.rs"]
mod tests;

fn try_sound_small_model_witness(
    decls: &BTreeMap<String, Sort>,
    assertions: &[Term],
) -> Option<Model> {
    let mut base = Model::default();
    let mut int_vars = Vec::new();
    let mut bool_vars = Vec::new();
    for (name, sort) in decls {
        match sort {
            Sort::Int => {
                base.ints.insert(name.clone(), 0);
                int_vars.push(name.clone());
            }
            Sort::Bool => {
                base.bools.insert(name.clone(), false);
                bool_vars.push(name.clone());
            }
            _ => {}
        }
    }
    if base.verifies_all(assertions) {
        return Some(base);
    }
    for &val in &[1i64, -1, 2, -2, 10] {
        let mut m = base.clone();
        for v in &int_vars {
            m.ints.insert(v.clone(), val);
        }
        if m.verifies_all(assertions) {
            return Some(m);
        }
    }
    for v in &int_vars {
        for &val in &[1i64, -1, 2, -2, 5, 10] {
            let mut m = base.clone();
            m.ints.insert(v.clone(), val);
            if m.verifies_all(assertions) {
                return Some(m);
            }
        }
    }
    for b in &bool_vars {
        let mut m = base.clone();
        m.bools.insert(b.clone(), true);
        if m.verifies_all(assertions) {
            return Some(m);
        }
    }
    if int_vars.len() <= 4 {
        let vals = [0i64, 1, -1, 2];
        let total = vals.len().pow(u32::try_from(int_vars.len()).unwrap_or(0));
        for mut idx in 0..total {
            let mut m = base.clone();
            for v in &int_vars {
                m.ints.insert(v.clone(), vals[idx % vals.len()]);
                idx /= vals.len();
            }
            if m.verifies_all(assertions) {
                return Some(m);
            }
        }
    }
    None
}
