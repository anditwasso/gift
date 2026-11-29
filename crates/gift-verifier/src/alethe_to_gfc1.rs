// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use crate::gfc1_cert::{
    FLAG_STRICT_NO_ASSUMED, FLAGS_KNOWN_MASK, GFC1_MAGIC, GFC1_VERSION_V2, MAX_PROOF_STEPS,
    OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE, OPCODE_EQ_CHAIN, OPCODE_FARKAS, OPCODE_RUP,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const DOMAIN_PROOF_FRAME_V2: &[u8] = b"GIFT:GFC1:V2:PROOF_FRAME\0";
const PROOF_FRAME_HEADER_LEN: usize = 12;
const PROOF_FRAME_DIGEST_LEN: usize = 32;

/// Default nesting depth ceiling for iterative Alethe S-expression parsing.
pub const MAX_SEXPR_DEPTH: usize = 256;
/// Default token count ceiling for Alethe proof tokenization.
pub const MAX_ALETHE_TOKENS: usize = 65_536;

/// Configurable resource limits for Alethe proof tokenization and iterative S-expression parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AletheLimits {
    /// Maximum parenthesis nesting depth accepted by the iterative S-expression parser.
    pub max_sexpr_depth: usize,
    /// Maximum token count accepted during Alethe proof tokenization.
    pub max_alethe_tokens: usize,
}

impl Default for AletheLimits {
    fn default() -> Self {
        Self {
            max_sexpr_depth: MAX_SEXPR_DEPTH,
            max_alethe_tokens: MAX_ALETHE_TOKENS,
        }
    }
}

impl AletheLimits {
    /// Constructs custom Alethe parser limits.
    #[inline]
    pub const fn new(max_sexpr_depth: usize, max_alethe_tokens: usize) -> Self {
        Self {
            max_sexpr_depth,
            max_alethe_tokens,
        }
    }

    #[inline]
    pub const fn with_max_sexpr_depth(mut self, max_sexpr_depth: usize) -> Self {
        self.max_sexpr_depth = max_sexpr_depth;
        self
    }

    #[inline]
    pub const fn with_max_alethe_tokens(mut self, max_alethe_tokens: usize) -> Self {
        self.max_alethe_tokens = max_alethe_tokens;
        self
    }

    /// Validates that configured limits are strictly positive (fail-closed on zero).
    pub fn validate(&self) -> Result<(), AletheError> {
        if self.max_sexpr_depth == 0 {
            return Err(AletheError::SyntaxError(
                "AletheLimits::max_sexpr_depth must be at least 1".to_owned(),
            ));
        }
        if self.max_alethe_tokens == 0 {
            return Err(AletheError::SyntaxError(
                "AletheLimits::max_alethe_tokens must be at least 1".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Set of Alethe proof rules supported for translation into Wall 2 `GFC1 v2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AletheRule {
    Assume,
    Resolution,
    LiaGeneric,
    EqCongruent,
    AndElim,
    OrIntro,
}

impl AletheRule {
    /// Parses an enum variant from an Alethe rule name.
    #[inline]
    pub fn parse(name: &str) -> Result<Self, AletheError> {
        match name {
            "assume" => Ok(Self::Assume),
            "resolution" | "th_resolution" => Ok(Self::Resolution),
            "lia_generic" | "la_generic" => Ok(Self::LiaGeneric),
            "eq_congruent" | "cong" | "eq_transitive" => Ok(Self::EqCongruent),
            "and" | "and_elim" => Ok(Self::AndElim),
            "or" | "or_intro" => Ok(Self::OrIntro),
            other => Err(AletheError::UnsupportedRule(other.to_owned())),
        }
    }

    /// Maps to Wall 2 `GFC1 v2` three-primitive bytecode opcodes (`Assume` only registers a premise and emits no inference opcode).
    #[inline]
    pub const fn to_gfc1_opcode(self) -> Option<u8> {
        match self {
            Self::Assume => None,
            Self::Resolution | Self::AndElim | Self::OrIntro => Some(OPCODE_RUP),
            Self::LiaGeneric => Some(OPCODE_FARKAS),
            Self::EqCongruent => Some(OPCODE_EQ_CHAIN),
        }
    }
}

/// A single Alethe proof step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AletheStep {
    pub id: String,
    pub clause: Vec<String>,
    pub rule: AletheRule,
    pub premises: Vec<String>,
    pub args: Vec<String>,
}

impl AletheStep {
    /// Returns whether this step derives the empty clause `(cl)` or literal `false`.
    #[inline]
    pub fn is_empty_clause(&self) -> bool {
        self.clause.is_empty()
            || (self.clause.len() == 1 && self.clause.first().map(String::as_str) == Some("false"))
    }
}

/// Wall 2 `GFC1 v2` proof bytecode frame (magic `b"GFC1"`, version `2`, step opcodes, and deterministic digest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1ProofFrame {
    pub magic: [u8; 4],
    pub version: u16,
    pub flags: u16,
    pub step_opcodes: Vec<u8>,
    pub digest: [u8; 32],
}

impl Gfc1ProofFrame {
    /// Constructs a new frame with a deterministic domain-separated SHA-256 digest.
    pub fn new(flags: u16, step_opcodes: Vec<u8>) -> Self {
        let digest = compute_frame_digest(GFC1_MAGIC, GFC1_VERSION_V2, flags, &step_opcodes);
        Self {
            magic: GFC1_MAGIC,
            version: GFC1_VERSION_V2,
            flags,
            step_opcodes,
            digest,
        }
    }

    /// Encodes into a compact little-endian byte stream: `magic(4) || version(2) || flags(2) || count(4) || opcodes(N) || digest(32)`.
    pub fn encode(&self) -> Result<Vec<u8>, AletheError> {
        if self.step_opcodes.len() > MAX_PROOF_STEPS {
            return Err(AletheError::TooManySteps(self.step_opcodes.len()));
        }
        let total = PROOF_FRAME_HEADER_LEN
            .checked_add(self.step_opcodes.len())
            .and_then(|n| n.checked_add(PROOF_FRAME_DIGEST_LEN))
            .ok_or(AletheError::FrameTooShort)?;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&self.magic);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&(self.step_opcodes.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.step_opcodes);
        out.extend_from_slice(&self.digest);
        Ok(out)
    }
}

/// Error type for Alethe parsing, translation, and `GFC1 v2` frame verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AletheError {
    SyntaxError(String),
    UnsupportedRule(String),
    DuplicateStepId(String),
    UnknownPremise {
        step_id: String,
        premise: String,
    },
    InvalidInferenceStep {
        step_id: String,
        rule: AletheRule,
        detail: String,
    },
    EmptyProof,
    MissingEmptyClause,
    TooManySteps(usize),
    FrameTooShort,
    BadMagic,
    UnsupportedVersion(u16),
    NonZeroReservedFlags,
    InvalidOpcode(u8),
    AssumedOpcodeInStrictMode,
    TrailingBytes,
    DigestMismatch,
}

impl fmt::Display for AletheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SyntaxError(msg) => write!(f, "alethe syntax error: {msg}"),
            Self::UnsupportedRule(r) => write!(f, "unsupported alethe rule: {r}"),
            Self::DuplicateStepId(id) => write!(f, "duplicate alethe step id: {id}"),
            Self::UnknownPremise { step_id, premise } => {
                write!(f, "step `{step_id}` references unknown premise `{premise}`")
            }
            Self::InvalidInferenceStep {
                step_id,
                rule,
                detail,
            } => write!(f, "invalid inference step `{step_id}` ({rule:?}): {detail}"),
            Self::EmptyProof => write!(f, "alethe proof contains no steps"),
            Self::MissingEmptyClause => {
                write!(f, "alethe proof does not terminate with empty clause (cl)")
            }
            Self::TooManySteps(n) => write!(f, "proof exceeds max step budget: {n}"),
            Self::FrameTooShort => write!(f, "GFC1 proof frame is truncated"),
            Self::BadMagic => write!(f, "invalid GFC1 magic header"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported GFC1 version: {v}"),
            Self::NonZeroReservedFlags => write!(f, "non-zero reserved flags in GFC1 proof frame"),
            Self::InvalidOpcode(op) => write!(f, "unknown GFC1 proof opcode: 0x{op:02x}"),
            Self::AssumedOpcodeInStrictMode => {
                write!(f, "assumed/trusted opcode 0xFF rejected in strict mode")
            }
            Self::TrailingBytes => write!(f, "trailing bytes after GFC1 proof frame"),
            Self::DigestMismatch => write!(f, "GFC1 proof frame digest mismatch"),
        }
    }
}

impl std::error::Error for AletheError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SExpr<'a> {
    Atom(&'a str),
    List(Vec<SExpr<'a>>),
}

impl<'a> SExpr<'a> {
    fn render(&self) -> String {
        match self {
            Self::Atom(a) => (*a).to_owned(),
            Self::List(_) => {
                let mut out = String::new();
                self.render_into(&mut out);
                out
            }
        }
    }

    fn render_into(&self, out: &mut String) {
        match self {
            Self::Atom(a) => out.push_str(a),
            Self::List(items) => {
                out.push('(');
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        out.push(' ');
                    }
                    item.render_into(out);
                }
                out.push(')');
            }
        }
    }

    #[inline]
    fn as_atom(&self) -> Option<&'a str> {
        match self {
            Self::Atom(s) => Some(s),
            Self::List(_) => None,
        }
    }

    #[inline]
    fn as_list(&self) -> Option<&[SExpr<'a>]> {
        match self {
            Self::List(items) => Some(items.as_slice()),
            Self::Atom(_) => None,
        }
    }
}

#[inline]
fn push_bounded_token<'a>(
    tokens: &mut Vec<&'a str>,
    token: &'a str,
    max_alethe_tokens: usize,
) -> Result<(), AletheError> {
    if tokens.len() >= max_alethe_tokens {
        return Err(AletheError::SyntaxError(format!(
            "Alethe token count exceeds max_alethe_tokens ({max_alethe_tokens})"
        )));
    }
    tokens.push(token);
    Ok(())
}

fn tokenize_sexpr(input: &str, limits: AletheLimits) -> Result<Vec<&str>, AletheError> {
    let mut tokens = Vec::with_capacity((input.len() / 4).min(limits.max_alethe_tokens));
    let mut chars = input.char_indices().peekable();

    while let Some(&(start, ch)) = chars.peek() {
        match ch {
            c if c.is_whitespace() => {
                chars.next();
            }
            ';' => {
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '(' => {
                chars.next();
                let tok = input.get(start..start + 1).ok_or_else(|| {
                    AletheError::SyntaxError("invalid '(' token slice".to_owned())
                })?;
                push_bounded_token(&mut tokens, tok, limits.max_alethe_tokens)?;
            }
            ')' => {
                chars.next();
                let tok = input.get(start..start + 1).ok_or_else(|| {
                    AletheError::SyntaxError("invalid ')' token slice".to_owned())
                })?;
                push_bounded_token(&mut tokens, tok, limits.max_alethe_tokens)?;
            }
            '"' => {
                chars.next();
                let mut escaped = false;
                let mut closed_end: Option<usize> = None;
                for (idx, c) in chars.by_ref() {
                    if escaped {
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        closed_end = Some(idx + 1);
                        break;
                    }
                }
                let Some(end) = closed_end else {
                    return Err(AletheError::SyntaxError(
                        "unterminated string literal".to_owned(),
                    ));
                };
                let tok = input.get(start..end).ok_or_else(|| {
                    AletheError::SyntaxError("invalid string literal slice".to_owned())
                })?;
                push_bounded_token(&mut tokens, tok, limits.max_alethe_tokens)?;
            }
            _ => {
                let mut end = start + ch.len_utf8();
                chars.next();
                while let Some(&(idx, c)) = chars.peek() {
                    if c.is_whitespace() || c == '(' || c == ')' || c == ';' {
                        break;
                    }
                    end = idx + c.len_utf8();
                    chars.next();
                }
                let tok = input.get(start..end).ok_or_else(|| {
                    AletheError::SyntaxError("invalid atom token slice".to_owned())
                })?;
                push_bounded_token(&mut tokens, tok, limits.max_alethe_tokens)?;
            }
        }
    }
    Ok(tokens)
}

fn parse_sexprs<'a>(
    tokens: &[&'a str],
    limits: AletheLimits,
) -> Result<Vec<SExpr<'a>>, AletheError> {
    if tokens.len() > limits.max_alethe_tokens {
        return Err(AletheError::SyntaxError(format!(
            "Alethe token count exceeds max_alethe_tokens ({})",
            limits.max_alethe_tokens
        )));
    }
    let mut pos = 0usize;
    let mut exprs = Vec::with_capacity(tokens.len() / 8);
    while pos < tokens.len() {
        exprs.push(parse_one_sexpr(tokens, &mut pos, limits.max_sexpr_depth)?);
    }
    Ok(exprs)
}

/// Explicit-stack iterative S-expression parser bounded by `max_sexpr_depth` (zero call-stack recursion).
fn parse_one_sexpr<'a>(
    tokens: &[&'a str],
    pos: &mut usize,
    max_sexpr_depth: usize,
) -> Result<SExpr<'a>, AletheError> {
    let mut stack: Vec<Vec<SExpr<'a>>> = Vec::with_capacity(8);

    loop {
        let tok = *tokens.get(*pos).ok_or_else(|| {
            if stack.is_empty() {
                AletheError::SyntaxError("unexpected end of input".to_owned())
            } else {
                AletheError::SyntaxError("missing closing parenthesis".to_owned())
            }
        })?;
        *pos += 1;

        match tok {
            "(" => {
                if stack.len() >= max_sexpr_depth {
                    return Err(AletheError::SyntaxError(format!(
                        "s-expression nesting depth exceeds max_sexpr_depth ({max_sexpr_depth})"
                    )));
                }
                stack.push(Vec::with_capacity(4));
            }
            ")" => {
                let Some(completed) = stack.pop() else {
                    return Err(AletheError::SyntaxError(
                        "unexpected closing parenthesis".to_owned(),
                    ));
                };
                let node = SExpr::List(completed);
                if let Some(parent) = stack.last_mut() {
                    parent.push(node);
                } else {
                    return Ok(node);
                }
            }
            _ => {
                let node = SExpr::Atom(tok);
                if let Some(parent) = stack.last_mut() {
                    parent.push(node);
                } else {
                    return Ok(node);
                }
            }
        }
    }
}

/// Parses Alethe proof text using default `AletheLimits`, verifying step ID uniqueness and premise reference integrity.
pub fn parse_alethe_proof(input: &str) -> Result<Vec<AletheStep>, AletheError> {
    parse_alethe_proof_with_limits(input, AletheLimits::default())
}

/// Parses Alethe proof text with explicit configurable `AletheLimits`, verifying step ID uniqueness and premise reference integrity.
pub fn parse_alethe_proof_with_limits(
    input: &str,
    limits: AletheLimits,
) -> Result<Vec<AletheStep>, AletheError> {
    limits.validate()?;
    let tokens = tokenize_sexpr(input, limits)?;
    let top_exprs = parse_sexprs(&tokens, limits)?;
    if top_exprs.is_empty() {
        return Err(AletheError::EmptyProof);
    }

    // Accept an outer `(proof ...)` wrapper or a flat list of steps.
    let raw_steps: Vec<&SExpr> = if top_exprs.len() == 1 {
        if let Some(first) = top_exprs.first() {
            if let Some(list) = first.as_list() {
                match list.first().and_then(SExpr::as_atom) {
                    Some("assume") | Some("step") => vec![first],
                    Some("proof") | Some("unsat") => list.iter().skip(1).collect(),
                    _ => list.iter().collect(),
                }
            } else {
                top_exprs.iter().collect()
            }
        } else {
            top_exprs.iter().collect()
        }
    } else {
        top_exprs.iter().collect()
    };

    let mut steps = Vec::with_capacity(raw_steps.len());
    let mut defined_ids: BTreeSet<&str> = BTreeSet::new();

    for expr in raw_steps {
        let Some(items) = expr.as_list() else {
            return Err(AletheError::SyntaxError(
                "each Alethe proof step must be an s-expression list".to_owned(),
            ));
        };
        let head = items
            .first()
            .and_then(SExpr::as_atom)
            .ok_or_else(|| AletheError::SyntaxError("missing step command".to_owned()))?;

        let step = match head {
            "assume" => parse_assume_step(items)?,
            "step" => parse_inference_step(items)?,
            other => {
                return Err(AletheError::SyntaxError(format!(
                    "unsupported Alethe top-level command `{other}`"
                )));
            }
        };

        for prem in &step.premises {
            if !defined_ids.contains(prem.as_str()) {
                return Err(AletheError::UnknownPremise {
                    step_id: step.id,
                    premise: prem.clone(),
                });
            }
        }

        if let Some(id_str) = items.get(1).and_then(SExpr::as_atom)
            && !defined_ids.insert(id_str)
        {
            return Err(AletheError::DuplicateStepId(step.id));
        }

        steps.push(step);
    }

    if steps.is_empty() {
        return Err(AletheError::EmptyProof);
    }
    Ok(steps)
}

fn parse_assume_step(items: &[SExpr<'_>]) -> Result<AletheStep, AletheError> {
    if items.len() != 3 {
        return Err(AletheError::SyntaxError(
            "assume requires exactly 2 arguments: (assume <id> <term>)".to_owned(),
        ));
    }
    let id = items
        .get(1)
        .and_then(SExpr::as_atom)
        .ok_or_else(|| AletheError::SyntaxError("assume id must be an atom".to_owned()))?
        .to_owned();
    let formula = items
        .get(2)
        .ok_or_else(|| AletheError::SyntaxError("assume missing formula".to_owned()))?
        .render();

    Ok(AletheStep {
        id,
        clause: vec![formula],
        rule: AletheRule::Assume,
        premises: Vec::new(),
        args: Vec::new(),
    })
}

fn parse_inference_step(items: &[SExpr<'_>]) -> Result<AletheStep, AletheError> {
    if items.len() < 5 {
        return Err(AletheError::SyntaxError(
            "step requires id, clause, and :rule".to_owned(),
        ));
    }
    let id = items
        .get(1)
        .and_then(SExpr::as_atom)
        .ok_or_else(|| AletheError::SyntaxError("step id must be an atom".to_owned()))?
        .to_owned();

    let clause_expr = items
        .get(2)
        .ok_or_else(|| AletheError::SyntaxError("step missing clause".to_owned()))?;
    let clause = parse_clause(clause_expr)?;

    let mut rule: Option<AletheRule> = None;
    let mut premises = Vec::new();
    let mut args = Vec::new();
    let mut saw_premises = false;
    let mut saw_args = false;

    let mut idx = 3usize;
    while idx < items.len() {
        let key = items
            .get(idx)
            .and_then(SExpr::as_atom)
            .ok_or_else(|| AletheError::SyntaxError("expected keyword attribute".to_owned()))?;
        let val = items
            .get(idx + 1)
            .ok_or_else(|| AletheError::SyntaxError(format!("missing value for {key}")))?;
        match key {
            ":rule" => {
                if rule.is_some() {
                    return Err(AletheError::SyntaxError(
                        "duplicate :rule attribute in step".to_owned(),
                    ));
                }
                let rule_name = val.as_atom().ok_or_else(|| {
                    AletheError::SyntaxError(":rule value must be an atom".to_owned())
                })?;
                let parsed_rule = AletheRule::parse(rule_name)?;
                if parsed_rule == AletheRule::Assume {
                    return Err(AletheError::SyntaxError(
                        "step command must not use :rule assume".to_owned(),
                    ));
                }
                rule = Some(parsed_rule);
            }
            ":premises" => {
                if saw_premises {
                    return Err(AletheError::SyntaxError(
                        "duplicate :premises attribute in step".to_owned(),
                    ));
                }
                saw_premises = true;
                let plist = val.as_list().ok_or_else(|| {
                    AletheError::SyntaxError(":premises value must be a list".to_owned())
                })?;
                premises.reserve(plist.len());
                for p in plist {
                    let pid = p.as_atom().ok_or_else(|| {
                        AletheError::SyntaxError("premise id must be an atom".to_owned())
                    })?;
                    premises.push(pid.to_owned());
                }
            }
            ":args" => {
                if saw_args {
                    return Err(AletheError::SyntaxError(
                        "duplicate :args attribute in step".to_owned(),
                    ));
                }
                saw_args = true;
                let alist = val.as_list().ok_or_else(|| {
                    AletheError::SyntaxError(":args value must be a list".to_owned())
                })?;
                args.reserve(alist.len());
                for a in alist {
                    args.push(a.render());
                }
            }
            other => {
                return Err(AletheError::SyntaxError(format!(
                    "unsupported step attribute `{other}`"
                )));
            }
        }
        idx += 2;
    }

    let rule = rule.ok_or_else(|| AletheError::SyntaxError("step missing :rule".to_owned()))?;
    Ok(AletheStep {
        id,
        clause,
        rule,
        premises,
        args,
    })
}

fn parse_clause(expr: &SExpr<'_>) -> Result<Vec<String>, AletheError> {
    let Some(list) = expr.as_list() else {
        return Err(AletheError::SyntaxError(
            "clause must be a list starting with `cl`".to_owned(),
        ));
    };
    if list.first().and_then(SExpr::as_atom) != Some("cl") {
        return Err(AletheError::SyntaxError(
            "clause must start with `cl`".to_owned(),
        ));
    }
    Ok(list.iter().skip(1).map(SExpr::render).collect())
}

#[inline]
fn is_balanced_single_sexpr(s: &str) -> bool {
    let s = s.trim();
    let bytes = s.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    if first == b'(' {
        if bytes.last() != Some(&b')') {
            return false;
        }
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        for (i, &b) in bytes.iter().enumerate() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'(' => depth += 1,
                b')' => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                    if depth == 0 && i + 1 != bytes.len() {
                        return false;
                    }
                }
                _ => {}
            }
        }
        depth == 0 && !in_string
    } else if first == b'"' {
        if bytes.len() < 2 || bytes.last() != Some(&b'"') {
            return false;
        }
        let mut escaped = false;
        for (i, &b) in bytes.iter().enumerate().skip(1) {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                return i + 1 == bytes.len();
            }
        }
        false
    } else {
        !s.chars()
            .any(|c| c.is_whitespace() || c == '(' || c == ')' || c == '"')
    }
}

#[inline]
fn strip_not(lit: &str) -> Option<&str> {
    let s = lit.trim();
    if !is_balanced_single_sexpr(s) {
        return None;
    }
    let inner = s.strip_prefix('(')?.strip_suffix(')')?.trim();
    let rest = inner.strip_prefix("not")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let arg = rest.trim();
    if is_balanced_single_sexpr(arg) {
        Some(arg)
    } else {
        None
    }
}

fn split_sexpr_list(s: &str) -> Option<Vec<&str>> {
    let s = s.trim();
    if !is_balanced_single_sexpr(s) {
        return None;
    }
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    let bytes = inner.as_bytes();
    let mut parts = Vec::with_capacity(4);
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut start: Option<usize> = None;

    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => {
                if start.is_none() {
                    start = Some(i);
                }
                in_string = true;
            }
            b'(' => {
                if start.is_none() {
                    start = Some(i);
                }
                depth += 1;
            }
            b')' => {
                depth = depth.checked_sub(1)?;
            }
            b if b.is_ascii_whitespace() && depth == 0 => {
                if let Some(st) = start.take() {
                    parts.push(inner.get(st..i)?);
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(i);
                }
            }
        }
    }
    if depth != 0 || in_string {
        return None;
    }
    if let Some(st) = start {
        parts.push(inner.get(st..)?);
    }
    Some(parts)
}

#[inline]
fn is_positive_int_coeff(arg: &str) -> bool {
    let s = arg.trim();
    !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u128>().ok().is_some_and(|n| n > 0)
}

fn is_arithmetic_comparison(lit: &str) -> bool {
    let mut cur = lit.trim();
    while let Some(inner) = strip_not(cur) {
        cur = inner;
    }
    let Some(parts) = split_sexpr_list(cur) else {
        return false;
    };
    if parts.len() != 3 {
        return false;
    }
    let Some(&op) = parts.first() else {
        return false;
    };
    if !matches!(op, "<" | "<=" | ">" | ">=" | "=") {
        return false;
    }
    let (Some(&lhs), Some(&rhs)) = (parts.get(1), parts.get(2)) else {
        return false;
    };
    let lhs = lhs.trim();
    let rhs = rhs.trim();
    !lhs.is_empty()
        && !rhs.is_empty()
        && lhs != "true"
        && lhs != "false"
        && rhs != "true"
        && rhs != "false"
        && is_balanced_single_sexpr(lhs)
        && is_balanced_single_sexpr(rhs)
}

#[derive(Debug, Clone, Default)]
struct LinearForm {
    coeffs: BTreeMap<String, i128>,
    constant: i128,
}

impl LinearForm {
    fn add_scaled(&mut self, other: &Self, scale: i128) -> Option<()> {
        for (var, &c) in &other.coeffs {
            let scaled = c.checked_mul(scale)?;
            let entry = self.coeffs.entry(var.clone()).or_insert(0);
            *entry = entry.checked_add(scaled)?;
        }
        let scaled_const = other.constant.checked_mul(scale)?;
        self.constant = self.constant.checked_add(scaled_const)?;
        Some(())
    }

    #[inline]
    fn is_positive_contradiction(&self) -> bool {
        self.constant > 0 && self.coeffs.values().all(|&c| c == 0)
    }
}

enum ParsedLinearConstraint {
    Le(LinearForm),
    Eq(LinearForm),
}

fn parse_linear_expr(expr: &str, depth: usize) -> Option<LinearForm> {
    if depth > MAX_SEXPR_DEPTH {
        return None;
    }
    let s = expr.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(val) = s.parse::<i128>() {
        return Some(LinearForm {
            coeffs: BTreeMap::new(),
            constant: val,
        });
    }
    if let Some(parts) = split_sexpr_list(s) {
        return match parts.as_slice() {
            ["+", rest @ ..] if !rest.is_empty() => {
                let mut acc = LinearForm::default();
                for item in rest {
                    let term = parse_linear_expr(item, depth + 1)?;
                    acc.add_scaled(&term, 1)?;
                }
                Some(acc)
            }
            ["-", arg] => {
                let inner = parse_linear_expr(arg, depth + 1)?;
                let mut acc = LinearForm::default();
                acc.add_scaled(&inner, -1)?;
                Some(acc)
            }
            ["-", first, rest @ ..] if !rest.is_empty() => {
                let mut acc = parse_linear_expr(first, depth + 1)?;
                for item in rest {
                    let rhs = parse_linear_expr(item, depth + 1)?;
                    acc.add_scaled(&rhs, -1)?;
                }
                Some(acc)
            }
            ["*", a, b] => {
                let fa = parse_linear_expr(a, depth + 1)?;
                let fb = parse_linear_expr(b, depth + 1)?;
                if fa.coeffs.is_empty() {
                    let mut acc = LinearForm::default();
                    acc.add_scaled(&fb, fa.constant)?;
                    Some(acc)
                } else if fb.coeffs.is_empty() {
                    let mut acc = LinearForm::default();
                    acc.add_scaled(&fa, fb.constant)?;
                    Some(acc)
                } else {
                    None
                }
            }
            _ => None,
        };
    }
    if s == "true" || s == "false" || !is_balanced_single_sexpr(s) {
        return None;
    }
    let mut coeffs = BTreeMap::new();
    coeffs.insert(s.to_owned(), 1);
    Some(LinearForm {
        coeffs,
        constant: 0,
    })
}

fn parse_linear_comparison(lit: &str) -> Option<ParsedLinearConstraint> {
    let mut cur = lit.trim();
    let mut negated = false;
    while let Some(inner) = strip_not(cur) {
        cur = inner;
        negated = !negated;
    }
    let parts = split_sexpr_list(cur)?;
    let [op, lhs_s, rhs_s] = parts.as_slice() else {
        return None;
    };
    let lhs = parse_linear_expr(lhs_s, 0)?;
    let rhs = parse_linear_expr(rhs_s, 0)?;
    let mut diff = lhs.clone();
    diff.add_scaled(&rhs, -1)?;
    let mut rev = rhs;
    rev.add_scaled(&lhs, -1)?;

    match (*op, negated) {
        ("<=", false) | (">", true) => Some(ParsedLinearConstraint::Le(diff)),
        ("<", false) | (">=", true) => {
            diff.constant = diff.constant.checked_add(1)?;
            Some(ParsedLinearConstraint::Le(diff))
        }
        (">=", false) | ("<", true) => Some(ParsedLinearConstraint::Le(rev)),
        (">", false) | ("<=", true) => {
            rev.constant = rev.constant.checked_add(1)?;
            Some(ParsedLinearConstraint::Le(rev))
        }
        ("=", false) => Some(ParsedLinearConstraint::Eq(diff)),
        _ => None,
    }
}

fn verify_lia_farkas_contradiction(premise_steps: &[&AletheStep], args: &[String]) -> bool {
    let mut base = LinearForm::default();
    let mut eq_terms: Vec<(LinearForm, i128)> = Vec::new();

    for (prem, coeff_str) in premise_steps.iter().zip(args.iter()) {
        let Ok(coeff_u) = coeff_str.trim().parse::<u128>() else {
            return false;
        };
        let Ok(coeff) = i128::try_from(coeff_u) else {
            return false;
        };
        if coeff <= 0 {
            return false;
        }
        let Some(lit) = prem.clause.first() else {
            return false;
        };
        let Some(constraint) = parse_linear_comparison(lit) else {
            return false;
        };
        match constraint {
            ParsedLinearConstraint::Le(form) => {
                if base.add_scaled(&form, coeff).is_none() {
                    return false;
                }
            }
            ParsedLinearConstraint::Eq(form) => {
                if eq_terms.len() >= 4 {
                    return false;
                }
                eq_terms.push((form, coeff));
            }
        }
    }

    if eq_terms.is_empty() {
        return base.is_positive_contradiction();
    }
    let combinations = 1usize << eq_terms.len();
    for mask in 0..combinations {
        let mut trial = base.clone();
        let mut ok = true;
        for (idx, (form, coeff)) in eq_terms.iter().enumerate() {
            let signed = if (mask & (1usize << idx)) != 0 {
                *coeff
            } else {
                match coeff.checked_neg() {
                    Some(neg) => neg,
                    None => {
                        ok = false;
                        break;
                    }
                }
            };
            if trial.add_scaled(form, signed).is_none() {
                ok = false;
                break;
            }
        }
        if ok && trial.is_positive_contradiction() {
            return true;
        }
    }
    false
}

#[inline]
fn parse_equality(lit: &str) -> Option<(&str, &str)> {
    let parts = split_sexpr_list(lit)?;
    if parts.len() == 3 && parts.first().copied() == Some("=") {
        let lhs = parts.get(1)?.trim();
        let rhs = parts.get(2)?.trim();
        if !lhs.is_empty() && !rhs.is_empty() {
            return Some((lhs, rhs));
        }
    }
    None
}

fn are_eq_connected<'a>(eqs: &[(&'a str, &'a str)], start: &'a str, target: &'a str) -> bool {
    if start == target {
        return true;
    }
    let mut visited: BTreeSet<&'a str> = BTreeSet::new();
    let mut queue: Vec<&'a str> = Vec::with_capacity(eqs.len().saturating_add(1));
    visited.insert(start);
    queue.push(start);
    let mut head = 0usize;
    while let Some(&cur) = queue.get(head) {
        head += 1;
        for &(l, r) in eqs {
            let next = if cur == l {
                Some(r)
            } else if cur == r {
                Some(l)
            } else {
                None
            };
            if let Some(n) = next {
                if n == target {
                    return true;
                }
                if visited.insert(n) {
                    queue.push(n);
                }
            }
        }
    }
    false
}

fn terms_equal_or_congruent<'a>(eqs: &[(&'a str, &'a str)], lhs: &'a str, rhs: &'a str) -> bool {
    if are_eq_connected(eqs, lhs, rhs) {
        return true;
    }
    let (Some(lhs_parts), Some(rhs_parts)) = (split_sexpr_list(lhs), split_sexpr_list(rhs)) else {
        return false;
    };
    if lhs_parts.len() < 2 || lhs_parts.len() != rhs_parts.len() {
        return false;
    }
    if lhs_parts.first() != rhs_parts.first() {
        return false;
    }
    lhs_parts
        .iter()
        .skip(1)
        .zip(rhs_parts.iter().skip(1))
        .all(|(&a, &b)| are_eq_connected(eqs, a, b))
}

fn resolve_two_clauses<'a, 'c>(
    current: &BTreeSet<&'a str>,
    prem_lits: &BTreeSet<&'a str>,
    concl_set: &BTreeSet<&'c str>,
) -> Option<BTreeSet<&'a str>> {
    let mut best_pivot: Option<(&'a str, &'a str)> = None;
    let mut found_ideal = false;
    for &a in current {
        for &b in prem_lits {
            if is_complementary(a, b) {
                let pivot_absent_in_concl = !concl_set.contains(a) && !concl_set.contains(b);
                if pivot_absent_in_concl {
                    best_pivot = Some((a, b));
                    found_ideal = true;
                    break;
                }
                if best_pivot.is_none() {
                    best_pivot = Some((a, b));
                }
            }
        }
        if found_ideal {
            break;
        }
    }
    let (pivot_a, pivot_b) = best_pivot?;
    let mut next: BTreeSet<&'a str> = BTreeSet::new();
    for &lit in current {
        if lit != pivot_a {
            next.insert(lit);
        }
    }
    for &lit in prem_lits {
        if lit != pivot_b {
            next.insert(lit);
        }
    }
    Some(next)
}

fn verify_chain_resolution(step: &AletheStep, premise_steps: &[&AletheStep]) -> bool {
    let concl_set: BTreeSet<&str> = if step.is_empty_clause() {
        BTreeSet::new()
    } else {
        step.clause.iter().map(|s| s.trim()).collect()
    };

    let prem_sets: Vec<BTreeSet<&str>> = premise_steps
        .iter()
        .map(|p| p.clause.iter().map(|s| s.trim()).collect())
        .collect();

    let Some(first_set) = prem_sets.first() else {
        return false;
    };

    // Pass 1: standard Alethe left-to-right chain resolution.
    let mut cur = first_set.clone();
    let mut chain_ok = true;
    for pset in prem_sets.iter().skip(1) {
        if let Some(next) = resolve_two_clauses(&cur, pset, &concl_set) {
            cur = next;
        } else {
            chain_ok = false;
            break;
        }
    }
    if chain_ok && cur == concl_set {
        return true;
    }

    // Pass 2: order-independent worklist resolution consuming every premise once.
    let mut cur = first_set.clone();
    let mut used = vec![false; prem_sets.len()];
    if let Some(u0) = used.first_mut() {
        *u0 = true;
    }
    let mut remaining = prem_sets.len().saturating_sub(1);
    while remaining > 0 {
        let mut progressed = false;
        for (idx, pset) in prem_sets.iter().enumerate() {
            if used.get(idx).copied().unwrap_or(true) {
                continue;
            }
            if let Some(next) = resolve_two_clauses(&cur, pset, &concl_set) {
                cur = next;
                if let Some(slot) = used.get_mut(idx) {
                    *slot = true;
                }
                remaining = remaining.saturating_sub(1);
                progressed = true;
                break;
            }
        }
        if !progressed {
            return false;
        }
    }
    cur == concl_set
}

#[inline]
fn is_complementary(a: &str, b: &str) -> bool {
    strip_not(a) == Some(b.trim()) || strip_not(b) == Some(a.trim())
}

#[inline]
fn is_tautology_clause(clause: &[String]) -> bool {
    clause.len() == 1 && clause.first().map(|s| s.trim()) == Some("true")
}

fn extract_and_conjuncts(formula: &str) -> Option<Vec<&str>> {
    let s = formula.trim();
    let inner = s.strip_prefix('(')?.strip_suffix(')')?.trim();
    let rest = inner.strip_prefix("and")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let mut out = Vec::with_capacity(4);
    let mut start: Option<usize> = None;
    let mut depth = 0usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '(' => {
                if start.is_none() {
                    start = Some(idx);
                }
                depth += 1;
            }
            ')' => {
                if start.is_none() {
                    start = Some(idx);
                }
                depth = depth.saturating_sub(1);
            }
            c if c.is_whitespace() && depth == 0 => {
                if let Some(st) = start.take() {
                    out.push(rest.get(st..idx)?);
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(idx);
                }
            }
        }
    }
    if let Some(st) = start {
        out.push(rest.get(st..)?);
    }
    if out.is_empty() { None } else { Some(out) }
}

fn validate_inference_step(
    step: &AletheStep,
    premise_steps: &[&AletheStep],
) -> Result<(), AletheError> {
    let make_err = |detail: &str| AletheError::InvalidInferenceStep {
        step_id: step.id.clone(),
        rule: step.rule,
        detail: detail.to_owned(),
    };

    match step.rule {
        AletheRule::Assume => {
            if !step.premises.is_empty() {
                return Err(make_err("assume step must not declare premises"));
            }
            if step.clause.len() != 1 {
                return Err(make_err("assume step must contain exactly one formula"));
            }
        }
        AletheRule::Resolution => {
            if premise_steps.len() < 2 {
                return Err(make_err("resolution requires at least 2 premises"));
            }
            let total_lits: usize = premise_steps.iter().map(|p| p.clause.len()).sum();
            let mut all_prem_lits: Vec<&str> = Vec::with_capacity(total_lits);
            for prem in premise_steps {
                if prem.clause.is_empty() {
                    return Err(make_err("resolution premise cannot be an empty clause"));
                }
                for lit in &prem.clause {
                    all_prem_lits.push(lit.trim());
                }
            }
            for concl_lit in &step.clause {
                let c = concl_lit.trim();
                if c != "false" && !all_prem_lits.contains(&c) {
                    return Err(make_err(
                        "resolution conclusion introduces literal absent from all premises",
                    ));
                }
            }
            if !verify_chain_resolution(step, premise_steps) {
                return Err(make_err(
                    "resolution requires real complementary pivot elimination matching exact remaining literals",
                ));
            }
        }
        AletheRule::LiaGeneric => {
            if premise_steps.len() < 2 {
                return Err(make_err("lia_generic requires at least 2 premises"));
            }
            if step.args.is_empty() {
                return Err(make_err(
                    "lia_generic requires non-empty positive integer Farkas coefficients in :args",
                ));
            }
            if step.args.len() != premise_steps.len() {
                return Err(make_err(
                    "lia_generic :args count must match :premises count",
                ));
            }
            for coeff in &step.args {
                if !is_positive_int_coeff(coeff) {
                    return Err(make_err(
                        "lia_generic :args must contain only positive integer coefficients",
                    ));
                }
            }
            for prem in premise_steps {
                if prem.clause.len() != 1 || is_tautology_clause(&prem.clause) {
                    return Err(make_err(
                        "lia_generic premise must be a single non-tautological arithmetic comparison",
                    ));
                }
                let Some(lit) = prem.clause.first() else {
                    return Err(make_err("lia_generic premise missing literal"));
                };
                if !is_arithmetic_comparison(lit) {
                    return Err(make_err(
                        "lia_generic premise must be a real arithmetic comparison formula",
                    ));
                }
            }
            if !verify_lia_farkas_contradiction(premise_steps, &step.args) {
                return Err(make_err(
                    "lia_generic Farkas linear combination does not derive a positive contradiction",
                ));
            }
            if !step.is_empty_clause() {
                for lit in &step.clause {
                    if !is_arithmetic_comparison(lit) {
                        return Err(make_err(
                            "lia_generic conclusion literals must be arithmetic comparison formulas",
                        ));
                    }
                    let negates_premise = premise_steps
                        .iter()
                        .any(|p| p.clause.first().is_some_and(|pl| is_complementary(lit, pl)));
                    if !negates_premise {
                        return Err(make_err(
                            "lia_generic conclusion literal must negate one of its premises",
                        ));
                    }
                }
            }
        }
        AletheRule::EqCongruent => {
            if premise_steps.is_empty() {
                return Err(make_err("eq_congruent requires at least 1 premise"));
            }
            let mut pos_eqs: Vec<(&str, &str)> = Vec::with_capacity(premise_steps.len());
            let mut neg_eqs: Vec<(&str, &str)> = Vec::new();
            for prem in premise_steps {
                if prem.clause.len() != 1 || is_tautology_clause(&prem.clause) {
                    return Err(make_err(
                        "eq_congruent premise must be a single non-tautological equality literal",
                    ));
                }
                let Some(lit) = prem.clause.first() else {
                    return Err(make_err("eq_congruent premise missing literal"));
                };
                let trimmed = lit.trim();
                if let Some(eq) = parse_equality(trimmed) {
                    pos_eqs.push(eq);
                } else if let Some(inner) = strip_not(trimmed) {
                    let Some(eq) = parse_equality(inner) else {
                        return Err(make_err(
                            "eq_congruent negated premise must be a negated equality `(not (= ...))`",
                        ));
                    };
                    neg_eqs.push(eq);
                } else {
                    return Err(make_err(
                        "eq_congruent premise must be an equality `(= ...)` or negated equality `(not (= ...))`",
                    ));
                }
            }
            if step.is_empty_clause() {
                if premise_steps.len() < 2 || pos_eqs.is_empty() || neg_eqs.is_empty() {
                    return Err(make_err(
                        "eq_congruent deriving empty clause requires positive equalities contradicting a negated equality",
                    ));
                }
                let contradicts = neg_eqs
                    .iter()
                    .any(|&(dl, dr)| terms_equal_or_congruent(&pos_eqs, dl, dr));
                if !contradicts {
                    return Err(make_err(
                        "eq_congruent empty clause conclusion is not structurally justified by equality premises",
                    ));
                }
            } else {
                if !neg_eqs.is_empty() {
                    return Err(make_err(
                        "eq_congruent deriving a positive equality requires positive equality premises",
                    ));
                }
                let Some(concl) = step.clause.first() else {
                    return Err(make_err("eq_congruent conclusion missing"));
                };
                if step.clause.len() != 1 {
                    return Err(make_err(
                        "eq_congruent non-empty conclusion must be a single equality `(= ...)`",
                    ));
                }
                let Some((c_lhs, c_rhs)) = parse_equality(concl.trim()) else {
                    return Err(make_err(
                        "eq_congruent non-empty conclusion must be a balanced binary equality `(= lhs rhs)`",
                    ));
                };
                if !terms_equal_or_congruent(&pos_eqs, c_lhs, c_rhs) {
                    return Err(make_err(
                        "eq_congruent conclusion terms are not structurally related by premise equalities",
                    ));
                }
            }
        }
        AletheRule::AndElim => {
            if premise_steps.len() != 1 {
                return Err(make_err("and_elim requires exactly 1 premise"));
            }
            if step.is_empty_clause() || step.clause.len() != 1 {
                return Err(make_err(
                    "and_elim must derive a single non-empty conjunct literal",
                ));
            }
            let Some(prem) = premise_steps.first() else {
                return Err(make_err("and_elim missing premise"));
            };
            let Some(prem_formula) = prem.clause.first() else {
                return Err(make_err("and_elim premise clause is empty"));
            };
            let Some(conjuncts) = extract_and_conjuncts(prem_formula) else {
                return Err(make_err(
                    "and_elim premise must be a conjunction `(and ...)`",
                ));
            };
            let Some(concl) = step.clause.first() else {
                return Err(make_err("and_elim conclusion missing"));
            };
            let concl_trimmed = concl.trim();
            if !conjuncts.iter().any(|c| c.trim() == concl_trimmed) {
                return Err(make_err(
                    "and_elim derived literal is not a conjunct of the premise",
                ));
            }
        }
        AletheRule::OrIntro => {
            if premise_steps.len() != 1 {
                return Err(make_err("or_intro requires exactly 1 premise"));
            }
            if step.is_empty_clause() {
                return Err(make_err("or_intro cannot derive the empty clause"));
            }
            let Some(prem) = premise_steps.first() else {
                return Err(make_err("or_intro missing premise"));
            };
            if prem.clause.is_empty() {
                return Err(make_err("or_intro premise clause cannot be empty"));
            }
            for lit in &prem.clause {
                let lit_trimmed = lit.trim();
                if !step.clause.iter().any(|c| c.trim() == lit_trimmed) {
                    return Err(make_err(
                        "or_intro conclusion must contain all literals from its premise",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Translates a parsed sequence of Alethe steps into a Wall 2 `GFC1 v2` bytecode frame.
pub fn translate_alethe_steps(
    steps: &[AletheStep],
    strict: bool,
) -> Result<Gfc1ProofFrame, AletheError> {
    if steps.is_empty() {
        return Err(AletheError::EmptyProof);
    }

    let mut seen: BTreeMap<&str, &AletheStep> = BTreeMap::new();
    let mut opcodes = Vec::with_capacity(steps.len() + 1);
    let mut prem_steps: Vec<&AletheStep> = Vec::with_capacity(4);

    for step in steps {
        prem_steps.clear();
        prem_steps.reserve(step.premises.len());
        for prem in &step.premises {
            let Some(&prem_step) = seen.get(prem.as_str()) else {
                return Err(AletheError::UnknownPremise {
                    step_id: step.id.clone(),
                    premise: prem.clone(),
                });
            };
            prem_steps.push(prem_step);
        }
        validate_inference_step(step, &prem_steps)?;
        if seen.insert(step.id.as_str(), step).is_some() {
            return Err(AletheError::DuplicateStepId(step.id.clone()));
        }
        if let Some(op) = step.rule.to_gfc1_opcode() {
            opcodes.push(op);
        }
    }

    let Some(last) = steps.last() else {
        return Err(AletheError::EmptyProof);
    };
    if !last.is_empty_clause() {
        return Err(AletheError::MissingEmptyClause);
    }
    if last.rule == AletheRule::Assume {
        return Err(AletheError::InvalidInferenceStep {
            step_id: last.id.clone(),
            rule: last.rule,
            detail: "terminal empty clause must be derived by an inference step, not assumed"
                .to_owned(),
        });
    }
    if opcodes.is_empty() {
        return Err(AletheError::EmptyProof);
    }

    opcodes.push(OPCODE_EMPTY_CLAUSE);
    if opcodes.len() > MAX_PROOF_STEPS {
        return Err(AletheError::TooManySteps(opcodes.len()));
    }

    let flags = if strict { FLAG_STRICT_NO_ASSUMED } else { 0 };
    let frame = Gfc1ProofFrame::new(flags, opcodes);
    verify_gfc1_proof_frame(&frame, strict)?;
    Ok(frame)
}

/// End-to-end convenience entry point: parses Alethe proof text using default `AletheLimits` and translates it into an independently verified `GFC1 v2` bytecode frame.
pub fn translate_alethe_str(input: &str, strict: bool) -> Result<Gfc1ProofFrame, AletheError> {
    translate_alethe_str_with_limits(input, strict, AletheLimits::default())
}

/// End-to-end entry point with configurable `AletheLimits`: parses Alethe proof text and translates it into an independently verified `GFC1 v2` pure SHA-256 bytecode frame.
pub fn translate_alethe_str_with_limits(
    input: &str,
    strict: bool,
    limits: AletheLimits,
) -> Result<Gfc1ProofFrame, AletheError> {
    let steps = parse_alethe_proof_with_limits(input, limits)?;
    translate_alethe_steps(&steps, strict)
}

/// Independent Wall 2 frame verifier: checks magic, version, flags, opcode validity, empty-clause termination, and deterministic SHA-256 digest.
pub fn verify_gfc1_proof_frame(frame: &Gfc1ProofFrame, strict: bool) -> Result<(), AletheError> {
    if frame.magic != GFC1_MAGIC {
        return Err(AletheError::BadMagic);
    }
    if frame.version != GFC1_VERSION_V2 {
        return Err(AletheError::UnsupportedVersion(frame.version));
    }
    if (frame.flags & !FLAGS_KNOWN_MASK) != 0 {
        return Err(AletheError::NonZeroReservedFlags);
    }
    if frame.step_opcodes.is_empty() {
        return Err(AletheError::EmptyProof);
    }
    if frame.step_opcodes.len() > MAX_PROOF_STEPS {
        return Err(AletheError::TooManySteps(frame.step_opcodes.len()));
    }

    let enforce_strict = strict || (frame.flags & FLAG_STRICT_NO_ASSUMED) != 0;
    for &op in &frame.step_opcodes {
        match op {
            OPCODE_EMPTY_CLAUSE | OPCODE_RUP | OPCODE_EQ_CHAIN | OPCODE_FARKAS => {}
            OPCODE_ASSUMED_TRUSTED => {
                if enforce_strict {
                    return Err(AletheError::AssumedOpcodeInStrictMode);
                }
            }
            other => return Err(AletheError::InvalidOpcode(other)),
        }
    }

    if frame.step_opcodes.last().copied() != Some(OPCODE_EMPTY_CLAUSE) {
        return Err(AletheError::MissingEmptyClause);
    }
    let prefix_len = frame.step_opcodes.len().saturating_sub(1);
    let prefix = frame.step_opcodes.get(..prefix_len).unwrap_or(&[]);
    if prefix.contains(&OPCODE_EMPTY_CLAUSE) {
        return Err(AletheError::InvalidOpcode(OPCODE_EMPTY_CLAUSE));
    }
    let has_inference = if enforce_strict {
        !prefix.is_empty()
            && prefix
                .iter()
                .all(|&op| matches!(op, OPCODE_RUP | OPCODE_EQ_CHAIN | OPCODE_FARKAS))
    } else {
        !prefix.is_empty()
            && prefix.iter().any(|&op| {
                matches!(
                    op,
                    OPCODE_RUP | OPCODE_EQ_CHAIN | OPCODE_FARKAS | OPCODE_ASSUMED_TRUSTED
                )
            })
    };
    if !has_inference {
        return Err(AletheError::EmptyProof);
    }

    let expected =
        compute_frame_digest(frame.magic, frame.version, frame.flags, &frame.step_opcodes);
    if !ct_eq_32(&expected, &frame.digest) {
        return Err(AletheError::DigestMismatch);
    }
    Ok(())
}

/// Decodes from a raw byte stream and runs independent Wall 2 verification.
pub fn decode_and_verify_gfc1_proof_frame(
    bytes: &[u8],
    strict: bool,
) -> Result<Gfc1ProofFrame, AletheError> {
    if bytes.len() < PROOF_FRAME_HEADER_LEN + PROOF_FRAME_DIGEST_LEN {
        return Err(AletheError::FrameTooShort);
    }

    let magic_slice = bytes.get(0..4).ok_or(AletheError::FrameTooShort)?;
    let mut magic = [0u8; 4];
    magic.copy_from_slice(magic_slice);

    let ver_slice = bytes.get(4..6).ok_or(AletheError::FrameTooShort)?;
    let mut ver_bytes = [0u8; 2];
    ver_bytes.copy_from_slice(ver_slice);
    let version = u16::from_le_bytes(ver_bytes);

    let flags_slice = bytes.get(6..8).ok_or(AletheError::FrameTooShort)?;
    let mut flags_bytes = [0u8; 2];
    flags_bytes.copy_from_slice(flags_slice);
    let flags = u16::from_le_bytes(flags_bytes);

    let count_slice = bytes.get(8..12).ok_or(AletheError::FrameTooShort)?;
    let mut count_bytes = [0u8; 4];
    count_bytes.copy_from_slice(count_slice);
    let count = u32::from_le_bytes(count_bytes) as usize;
    if count > MAX_PROOF_STEPS {
        return Err(AletheError::TooManySteps(count));
    }

    let op_end = PROOF_FRAME_HEADER_LEN
        .checked_add(count)
        .ok_or(AletheError::FrameTooShort)?;
    let digest_end = op_end
        .checked_add(PROOF_FRAME_DIGEST_LEN)
        .ok_or(AletheError::FrameTooShort)?;
    if bytes.len() < digest_end {
        return Err(AletheError::FrameTooShort);
    }
    if bytes.len() > digest_end {
        return Err(AletheError::TrailingBytes);
    }

    let op_slice = bytes
        .get(PROOF_FRAME_HEADER_LEN..op_end)
        .ok_or(AletheError::FrameTooShort)?;
    let digest_slice = bytes
        .get(op_end..digest_end)
        .ok_or(AletheError::FrameTooShort)?;
    let mut digest = [0u8; 32];
    digest.copy_from_slice(digest_slice);

    let frame = Gfc1ProofFrame {
        magic,
        version,
        flags,
        step_opcodes: op_slice.to_vec(),
        digest,
    };
    verify_gfc1_proof_frame(&frame, strict)?;
    Ok(frame)
}

fn compute_frame_digest(magic: [u8; 4], version: u16, flags: u16, opcodes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update((DOMAIN_PROOF_FRAME_V2.len() as u16).to_le_bytes());
    h.update(DOMAIN_PROOF_FRAME_V2);
    h.update(magic);
    h.update(version.to_le_bytes());
    h.update(flags.to_le_bytes());
    h.update((opcodes.len() as u32).to_le_bytes());
    h.update(opcodes);
    h.finalize().into()
}

#[inline]
fn ct_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(*x) ^ core::hint::black_box(*y);
    }
    core::hint::black_box(diff) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smt_worker_pool::{NamedAssertion, SmtQueryResult, SmtWorkerConfig, SmtWorkerPool};

    const SAMPLE_ALETHE_PROOF: &str = r#"
; Alethe refutation exercising all 6 supported rules
(assume h0 (and p q))
(assume h1 (= a b))
(assume h2 (>= x 10))
(assume h3 (<= x 5))
(step t1 (cl p) :rule and_elim :premises (h0))
(step t2 (cl p r) :rule or_intro :premises (t1))
(step t3 (cl (= (f a) (f b))) :rule eq_congruent :premises (h1))
(step t4 (cl (not (>= x 10)) (not (<= x 5))) :rule lia_generic :premises (h2 h3) :args (1 1))
(step t5 (cl) :rule resolution :premises (t4 h2 h3))
"#;

    #[test]
    fn parse_and_translate_all_six_alethe_rules_roundtrip() {
        let Ok(steps) = parse_alethe_proof(SAMPLE_ALETHE_PROOF) else {
            panic!("sample Alethe proof must parse cleanly");
        };
        assert_eq!(steps.len(), 9);
        assert_eq!(steps.first().map(|s| s.rule), Some(AletheRule::Assume));
        assert_eq!(steps.get(4).map(|s| s.rule), Some(AletheRule::AndElim));
        assert_eq!(steps.get(5).map(|s| s.rule), Some(AletheRule::OrIntro));
        assert_eq!(steps.get(6).map(|s| s.rule), Some(AletheRule::EqCongruent));
        assert_eq!(steps.get(7).map(|s| s.rule), Some(AletheRule::LiaGeneric));
        assert_eq!(steps.get(8).map(|s| s.rule), Some(AletheRule::Resolution));

        let Ok(frame) = translate_alethe_steps(&steps, true) else {
            panic!("translation must succeed");
        };
        assert_eq!(frame.magic, *b"GFC1");
        assert_eq!(frame.version, 2);
        assert_eq!(frame.flags, FLAG_STRICT_NO_ASSUMED);
        assert_eq!(
            frame.step_opcodes,
            vec![
                OPCODE_RUP,
                OPCODE_RUP,
                OPCODE_EQ_CHAIN,
                OPCODE_FARKAS,
                OPCODE_RUP,
                OPCODE_EMPTY_CLAUSE,
            ]
        );

        let Ok(encoded) = frame.encode() else {
            panic!("frame encoding must succeed");
        };
        let Ok(decoded) = decode_and_verify_gfc1_proof_frame(&encoded, true) else {
            panic!("frame decoding and verification must succeed");
        };
        assert_eq!(decoded, frame);
    }

    #[test]
    fn verifier_rejects_tampered_digest_bad_magic_and_strict_assumed() {
        let Ok(frame) = translate_alethe_str(SAMPLE_ALETHE_PROOF, true) else {
            panic!("translation must succeed");
        };
        let Ok(mut raw) = frame.encode() else {
            panic!("encode must succeed");
        };

        // Tamper one byte in digest
        if let Some(last) = raw.last_mut() {
            *last ^= 0x01;
        }
        assert_eq!(
            decode_and_verify_gfc1_proof_frame(&raw, true),
            Err(AletheError::DigestMismatch)
        );

        // Bad magic
        let mut bad_magic = frame.clone();
        bad_magic.magic = *b"BAD!";
        assert_eq!(
            verify_gfc1_proof_frame(&bad_magic, true),
            Err(AletheError::BadMagic)
        );

        // Strict mode rejects OPCODE_ASSUMED_TRUSTED
        let assumed_frame =
            Gfc1ProofFrame::new(0, vec![OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE]);
        assert!(verify_gfc1_proof_frame(&assumed_frame, false).is_ok());
        assert_eq!(
            verify_gfc1_proof_frame(&assumed_frame, true),
            Err(AletheError::AssumedOpcodeInStrictMode)
        );
    }

    #[test]
    fn parser_rejects_unknown_premise_duplicate_id_and_missing_empty_clause() {
        let dangling = "(step t1 (cl) :rule resolution :premises (missing_h0))";
        assert!(matches!(
            parse_alethe_proof(dangling),
            Err(AletheError::UnknownPremise { .. })
        ));

        let dup = "(assume h0 p)\n(assume h0 q)";
        assert!(matches!(
            parse_alethe_proof(dup),
            Err(AletheError::DuplicateStepId(_))
        ));

        let non_empty_end = "(assume h0 p)\n(step t1 (cl p) :rule or_intro :premises (h0))";
        assert_eq!(
            translate_alethe_str(non_empty_end, true),
            Err(AletheError::MissingEmptyClause)
        );
    }

    #[test]
    fn iterative_parser_rejects_excessive_depth_and_token_flood() {
        let deep_open = "(".repeat(MAX_SEXPR_DEPTH + 4);
        let deep_close = ")".repeat(MAX_SEXPR_DEPTH + 4);
        let deep_input = format!("{deep_open}a{deep_close}");
        assert!(matches!(
            parse_alethe_proof(&deep_input),
            Err(AletheError::SyntaxError(_))
        ));

        let token_flood = "a ".repeat(MAX_ALETHE_TOKENS + 2);
        assert!(matches!(
            parse_alethe_proof(&token_flood),
            Err(AletheError::SyntaxError(_))
        ));
    }

    #[test]
    fn translator_rejects_forged_resolution_and_unsound_rule_steps() {
        let forged_single_res = "(assume h0 true)\n(step t1 (cl) :rule resolution :premises (h0))";
        assert!(matches!(
            translate_alethe_str(forged_single_res, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::Resolution,
                ..
            })
        ));

        let forged_taut_res =
            "(assume h0 true)\n(assume h1 true)\n(step t1 (cl) :rule resolution :premises (h0 h1))";
        assert!(matches!(
            translate_alethe_str(forged_taut_res, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::Resolution,
                ..
            })
        ));

        let forged_and = "(assume h0 (and p q))\n(step t1 (cl r) :rule and_elim :premises (h0))";
        assert!(matches!(
            translate_alethe_str(forged_and, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::AndElim,
                ..
            })
        ));

        let forged_or = "(assume h0 p)\n(step t1 (cl) :rule or_intro :premises (h0))";
        assert!(matches!(
            translate_alethe_str(forged_or, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::OrIntro,
                ..
            })
        ));

        let forged_lia = "(assume h0 true)\n(step t1 (cl) :rule lia_generic :premises (h0))";
        assert!(matches!(
            translate_alethe_str(forged_lia, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        let forged_eq = "(assume h0 (= a b))\n(step t1 (cl) :rule eq_congruent :premises (h0))";
        assert!(matches!(
            translate_alethe_str(forged_eq, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::EqCongruent,
                ..
            })
        ));
    }

    #[test]
    fn end_to_end_smt_pool_proof_translates_into_verified_gfc1_v2_frame() {
        let Ok(pool) = SmtWorkerPool::new_in_memory(SmtWorkerConfig::default()) else {
            panic!("in-memory pool creation must succeed");
        };
        let decls = vec!["(declare-const amount Int)".to_owned()];
        let assertions = vec![
            NamedAssertion::new("h_min", "(>= amount 100)"),
            NamedAssertion::new("h_max", "(<= amount 20)"),
        ];
        let Ok(SmtQueryResult::Unsat {
            alethe_proof: Some(proof_text),
            ..
        }) = pool.check_sat_scoped(&decls, &assertions)
        else {
            panic!("expected Unsat with synthesized Alethe proof");
        };

        // Raw label-only stub without arithmetic formulas or positive Farkas :args must be rejected.
        assert!(matches!(
            translate_alethe_str(&proof_text, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        // Grounded Alethe LIA proof with explicit arithmetic comparisons and positive :args translates cleanly.
        let grounded_proof = "(assume h0 (>= amount 100))
(assume h1 (<= amount 20))
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1 1))
";
        let Ok(frame) = translate_alethe_str(grounded_proof, true) else {
            panic!("grounded Alethe LIA proof must translate cleanly");
        };
        assert_eq!(frame.magic, *b"GFC1");
        assert_eq!(frame.version, 2);
        assert_eq!(frame.step_opcodes, vec![OPCODE_FARKAS, OPCODE_EMPTY_CLAUSE]);
        assert!(verify_gfc1_proof_frame(&frame, true).is_ok());
    }

    #[test]
    fn wall2_rejects_unsound_resolution_lia_eq_and_unbalanced_strip_not() {
        // strip_not rejects unbalanced parens and multi-arg not
        assert_eq!(strip_not("(not p)"), Some("p"));
        assert_eq!(strip_not("(not (>= x 10))"), Some("(>= x 10)"));
        assert_eq!(strip_not("(not p) (q)"), None);
        assert_eq!(strip_not("(not a b)"), None);
        assert_eq!(strip_not("(not (a) (b))"), None);

        // Resolution rejects dropping remaining literal to derive (cl)
        let res_drop_to_empty = "(assume h0 (and p q))
(step t0 (cl p) :rule and_elim :premises (h0))
(step t1 (cl p r) :rule or_intro :premises (t0))
(assume h1 (not p))
(step t2 (cl) :rule resolution :premises (t1 h1))
";
        assert!(matches!(
            translate_alethe_str(res_drop_to_empty, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::Resolution,
                ..
            })
        ));

        // Resolution rejects dropping literal without complementary pivot
        let res_no_pivot = "(assume h0 p)
(assume h1 q)
(step t1 (cl p) :rule resolution :premises (h0 h1))
(assume h2 (not p))
(step t2 (cl) :rule resolution :premises (t1 h2))
";
        assert!(matches!(
            translate_alethe_str(res_no_pivot, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::Resolution,
                ..
            })
        ));

        // LiaGeneric rejects non-arithmetic atom forgery and missing/zero/negative :args
        let lia_forged_atoms = "(assume h0 p)
(assume h1 q)
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1 1))
";
        assert!(matches!(
            translate_alethe_str(lia_forged_atoms, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        let lia_missing_args = "(assume h0 (>= x 10))
(assume h1 (<= x 5))
(step t1 (cl) :rule lia_generic :premises (h0 h1))
";
        assert!(matches!(
            translate_alethe_str(lia_missing_args, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        let lia_zero_coeff = "(assume h0 (>= x 10))
(assume h1 (<= x 5))
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1 0))
";
        assert!(matches!(
            translate_alethe_str(lia_zero_coeff, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        // EqCongruent rejects unrelated conclusion terms
        let eq_unrelated = "(assume h0 (= a b))
(step t1 (cl (= (f x) (f y))) :rule eq_congruent :premises (h0))
(assume h1 (not (= (f x) (f y))))
(step t2 (cl) :rule resolution :premises (t1 h1))
";
        assert!(matches!(
            translate_alethe_str(eq_unrelated, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::EqCongruent,
                ..
            })
        ));
    }

    #[test]
    fn configurable_alethe_limits_and_pure_sha256_gfc1_v2_digest() {
        let defaults = AletheLimits::default();
        assert_eq!(defaults.max_sexpr_depth, MAX_SEXPR_DEPTH);
        assert_eq!(defaults.max_alethe_tokens, MAX_ALETHE_TOKENS);
        assert!(defaults.validate().is_ok());

        // Zero limits fail closed.
        assert!(matches!(
            parse_alethe_proof_with_limits(
                SAMPLE_ALETHE_PROOF,
                AletheLimits::new(0, MAX_ALETHE_TOKENS),
            ),
            Err(AletheError::SyntaxError(_))
        ));
        assert!(matches!(
            parse_alethe_proof_with_limits(
                SAMPLE_ALETHE_PROOF,
                AletheLimits::new(MAX_SEXPR_DEPTH, 0),
            ),
            Err(AletheError::SyntaxError(_))
        ));

        // Tight custom depth and token limits reject larger proofs while accepting small ones.
        let tight_depth = AletheLimits::default().with_max_sexpr_depth(2);
        assert!(matches!(
            translate_alethe_str_with_limits(SAMPLE_ALETHE_PROOF, true, tight_depth),
            Err(AletheError::SyntaxError(_))
        ));

        let tight_tokens = AletheLimits::default().with_max_alethe_tokens(12);
        assert!(matches!(
            translate_alethe_str_with_limits(SAMPLE_ALETHE_PROOF, true, tight_tokens),
            Err(AletheError::SyntaxError(_))
        ));

        let minimal_proof = "(assume h0 (>= x 10))
(assume h1 (<= x 5))
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1 1))
";
        let custom_ok = AletheLimits::new(8, 64);
        let Ok(frame) = translate_alethe_str_with_limits(minimal_proof, true, custom_ok) else {
            panic!("minimal proof must fit within custom AletheLimits");
        };
        assert_eq!(frame.magic, GFC1_MAGIC);
        assert_eq!(frame.version, GFC1_VERSION_V2);

        // Independently verify GFC1 v2 pure SHA-256 domain-separated digest.
        let mut expected_hasher = Sha256::new();
        expected_hasher.update((DOMAIN_PROOF_FRAME_V2.len() as u16).to_le_bytes());
        expected_hasher.update(DOMAIN_PROOF_FRAME_V2);
        expected_hasher.update(GFC1_MAGIC);
        expected_hasher.update(GFC1_VERSION_V2.to_le_bytes());
        expected_hasher.update(FLAG_STRICT_NO_ASSUMED.to_le_bytes());
        expected_hasher.update((frame.step_opcodes.len() as u32).to_le_bytes());
        expected_hasher.update(&frame.step_opcodes);
        let expected_digest: [u8; 32] = expected_hasher.finalize().into();
        assert_eq!(frame.digest, expected_digest);
    }

    #[test]
    fn rejects_forged_alethe_certs_empty_step_proofs_and_tampered_gfc1_frames() {
        // 1. Forged terminal `(assume h_forge false)` after an unrelated step must fail closed.
        let forged_terminal_assume = "(assume h0 (and p q))
(step t1 (cl p) :rule and_elim :premises (h0))
(assume h_forge false)
";
        assert!(matches!(
            translate_alethe_str(forged_terminal_assume, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::Assume,
                ..
            })
        ));

        // 2. Forged `(step ... :rule assume)` must be rejected by the parser.
        let forged_step_assume = "(step t1 (cl false) :rule assume)";
        assert!(matches!(
            translate_alethe_str(forged_step_assume, true),
            Err(AletheError::SyntaxError(_))
        ));

        // 3. Duplicate `:rule`, `:premises`, or `:args` attributes must be rejected.
        let dup_rule = "(assume h0 p)\n(assume h1 (not p))\n(step t1 (cl) :rule resolution :rule lia_generic :premises (h0 h1))";
        assert!(matches!(
            parse_alethe_proof(dup_rule),
            Err(AletheError::SyntaxError(_))
        ));
        let dup_premises = "(assume h0 p)\n(assume h1 (not p))\n(step t1 (cl) :rule resolution :premises (h0) :premises (h1))";
        assert!(matches!(
            parse_alethe_proof(dup_premises),
            Err(AletheError::SyntaxError(_))
        ));
        let dup_args = "(assume h0 (>= x 10))\n(assume h1 (<= x 5))\n(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1) :args (1))";
        assert!(matches!(
            parse_alethe_proof(dup_args),
            Err(AletheError::SyntaxError(_))
        ));

        // 4. Forged Farkas LIA certificates (satisfiable bounds, uncancelled variables, wrong weights, unrelated conclusion) fail closed.
        let sat_bounds = "(assume h0 (>= x 5))
(assume h1 (<= x 10))
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1 1))
";
        assert!(matches!(
            translate_alethe_str(sat_bounds, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        let uncancelled_vars = "(assume h0 (>= x 10))
(assume h1 (<= y 5))
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (1 1))
";
        assert!(matches!(
            translate_alethe_str(uncancelled_vars, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        let bad_weights = "(assume h0 (>= x 10))
(assume h1 (<= x 5))
(step t1 (cl) :rule lia_generic :premises (h0 h1) :args (2 1))
";
        assert!(matches!(
            translate_alethe_str(bad_weights, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        let unrelated_concl = "(assume h0 (>= x 10))
(assume h1 (<= x 5))
(step t1 (cl (>= z 999)) :rule lia_generic :premises (h0 h1) :args (1 1))
(assume h2 (not (>= z 999)))
(step t2 (cl) :rule resolution :premises (t1 h2))
";
        assert!(matches!(
            translate_alethe_str(unrelated_concl, true),
            Err(AletheError::InvalidInferenceStep {
                rule: AletheRule::LiaGeneric,
                ..
            })
        ));

        // 5. Empty-step proofs and premature empty-clause opcodes fail closed.
        for empty_input in ["", "   ; comment only\n", "(proof)", "(unsat)"] {
            assert_eq!(
                translate_alethe_str(empty_input, true),
                Err(AletheError::EmptyProof)
            );
        }
        let zero_inference_frame =
            Gfc1ProofFrame::new(FLAG_STRICT_NO_ASSUMED, vec![OPCODE_EMPTY_CLAUSE]);
        assert_eq!(
            verify_gfc1_proof_frame(&zero_inference_frame, true),
            Err(AletheError::EmptyProof)
        );
        let premature_empty_frame =
            Gfc1ProofFrame::new(0, vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE, OPCODE_EMPTY_CLAUSE]);
        assert_eq!(
            verify_gfc1_proof_frame(&premature_empty_frame, false),
            Err(AletheError::InvalidOpcode(OPCODE_EMPTY_CLAUSE))
        );

        // 6. Tampered GFC1 wire frames (flipped opcode, flipped flags, reserved flag bit, truncated, trailing byte).
        let Ok(valid_frame) = translate_alethe_str(SAMPLE_ALETHE_PROOF, true) else {
            panic!("valid sample proof must translate");
        };
        let Ok(valid_bytes) = valid_frame.encode() else {
            panic!("valid frame must encode");
        };

        let mut flipped_opcode = valid_bytes.clone();
        if let Some(op) = flipped_opcode.get_mut(PROOF_FRAME_HEADER_LEN) {
            *op ^= 0x02;
        }
        assert_eq!(
            decode_and_verify_gfc1_proof_frame(&flipped_opcode, true),
            Err(AletheError::DigestMismatch)
        );

        let mut trailing = valid_bytes.clone();
        trailing.push(0x00);
        assert_eq!(
            decode_and_verify_gfc1_proof_frame(&trailing, true),
            Err(AletheError::TrailingBytes)
        );

        let truncated = valid_bytes.get(..valid_bytes.len().saturating_sub(1)).unwrap_or(&[]);
        assert_eq!(
            decode_and_verify_gfc1_proof_frame(truncated, true),
            Err(AletheError::FrameTooShort)
        );

        let reserved_flags_frame =
            Gfc1ProofFrame::new(0x8000, vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE]);
        assert_eq!(
            verify_gfc1_proof_frame(&reserved_flags_frame, true),
            Err(AletheError::NonZeroReservedFlags)
        );
    }
}
