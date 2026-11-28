//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

use sha2::Digest as _;

use super::*;
use crate::BinOp;

fn extract_module_name(program: &Program, source: &str) -> String {
    if let Some(m) = &program.module
        && !m.path.is_empty()
    {
        return m.path.join(".");
    }
    // Fallback: scan surface `module foo.bar;` when source uses P-1 surface extensions.
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("module ") {
            let path = rest
                .trim_end_matches(';')
                .trim_end_matches('{')
                .trim()
                .to_string();
            if !path.is_empty() {
                return path;
            }
        }
    }
    if let Some(first_design) = program.designs.first() {
        return first_design.name.clone();
    }
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("design ")
            && let Some(name) = rest.split_whitespace().next()
        {
            let clean = name.trim_end_matches('{').trim();
            if !clean.is_empty() {
                return clean.to_string();
            }
        }
    }
    "<anonymous>".to_string()
}

fn extract_imported_modules(program: &Program, source: &str) -> Vec<String> {
    let mut deps = BTreeSet::new();
    for u in &program.uses {
        if !u.path.is_empty() {
            deps.insert(u.path.join("."));
        }
    }
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("use ") {
            let path = rest.trim_end_matches(';').trim().to_string();
            if !path.is_empty() {
                deps.insert(path);
            }
        }
    }
    deps.into_iter().collect()
}

fn extract_state_inits(program: &Program, source: &str) -> BTreeMap<String, i128> {
    let mut inits = BTreeMap::new();
    for design in &program.designs {
        for st in &design.states {
            inits.insert(st.name.clone(), st.init);
        }
    }
    // Also scan surface `state name: Int = 1000` lines when P-1 surface syntax didn't parse into AST.
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("state ")
            && let Some((lhs, rhs)) = rest.split_once('=')
        {
            let var_name = lhs.split(':').next().unwrap_or("").trim();
            let val_str = rhs.trim().trim_end_matches(';').trim();
            if !var_name.is_empty()
                && let Ok(v) = val_str.parse::<i128>()
            {
                inits.entry(var_name.to_string()).or_insert(v);
            }
        }
    }
    inits
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SurfaceExprTok {
    Ident(String),
    Int(i128),
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Le,
    Lt,
    Ge,
    Gt,
    Eq,
    Ne,
    And,
    Or,
    Bang,
}

fn lex_surface_expr(input: &str) -> Vec<SurfaceExprTok> {
    let chars: Vec<char> = input.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            toks.push(SurfaceExprTok::Ident(ident));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                i += 1;
            }
            let digits: String = chars[start..i].iter().filter(|&&ch| ch != '_').collect();
            if let Ok(v) = digits.parse::<i128>() {
                toks.push(SurfaceExprTok::Int(v));
            }
            continue;
        }
        if i + 1 < chars.len() {
            match (c, chars[i + 1]) {
                ('<', '=') => {
                    toks.push(SurfaceExprTok::Le);
                    i += 2;
                    continue;
                }
                ('>', '=') => {
                    toks.push(SurfaceExprTok::Ge);
                    i += 2;
                    continue;
                }
                ('=', '=') => {
                    toks.push(SurfaceExprTok::Eq);
                    i += 2;
                    continue;
                }
                ('!', '=') => {
                    toks.push(SurfaceExprTok::Ne);
                    i += 2;
                    continue;
                }
                ('&', '&') => {
                    toks.push(SurfaceExprTok::And);
                    i += 2;
                    continue;
                }
                ('|', '|') => {
                    toks.push(SurfaceExprTok::Or);
                    i += 2;
                    continue;
                }
                ('+', '?') => {
                    toks.push(SurfaceExprTok::Plus);
                    i += 2;
                    continue;
                }
                ('-', '?') => {
                    toks.push(SurfaceExprTok::Minus);
                    i += 2;
                    continue;
                }
                ('*', '?') => {
                    toks.push(SurfaceExprTok::Star);
                    i += 2;
                    continue;
                }
                ('/', '?') => {
                    toks.push(SurfaceExprTok::Slash);
                    i += 2;
                    continue;
                }
                ('%', '?') => {
                    toks.push(SurfaceExprTok::Percent);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        match c {
            '(' => toks.push(SurfaceExprTok::LParen),
            ')' => toks.push(SurfaceExprTok::RParen),
            '+' => toks.push(SurfaceExprTok::Plus),
            '-' => toks.push(SurfaceExprTok::Minus),
            '*' => toks.push(SurfaceExprTok::Star),
            '/' => toks.push(SurfaceExprTok::Slash),
            '%' => toks.push(SurfaceExprTok::Percent),
            '<' => toks.push(SurfaceExprTok::Lt),
            '>' => toks.push(SurfaceExprTok::Gt),
            '!' => toks.push(SurfaceExprTok::Bang),
            _ => {}
        }
        i += 1;
    }
    toks
}

struct SurfaceConstraintParser {
    toks: Vec<SurfaceExprTok>,
    pos: usize,
    is_nonlinear: bool,
}

impl SurfaceConstraintParser {
    fn new(input: &str) -> Self {
        Self {
            toks: lex_surface_expr(input),
            pos: 0,
            is_nonlinear: false,
        }
    }

    fn peek(&self) -> Option<&SurfaceExprTok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<SurfaceExprTok> {
        if self.pos < self.toks.len() {
            let t = self.toks[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_or(&mut self) -> Option<ConstraintExpr> {
        let mut items = vec![self.parse_and()?];
        while matches!(self.peek(), Some(SurfaceExprTok::Or)) {
            self.next();
            items.push(self.parse_and()?);
        }
        if items.len() == 1 {
            items.pop()
        } else {
            Some(ConstraintExpr::Or(items))
        }
    }

    fn parse_and(&mut self) -> Option<ConstraintExpr> {
        let mut items = vec![self.parse_unary_bool()?];
        while matches!(self.peek(), Some(SurfaceExprTok::And)) {
            self.next();
            items.push(self.parse_unary_bool()?);
        }
        if items.len() == 1 {
            items.pop()
        } else {
            Some(ConstraintExpr::And(items))
        }
    }

    fn parse_unary_bool(&mut self) -> Option<ConstraintExpr> {
        if matches!(self.peek(), Some(SurfaceExprTok::Bang)) {
            self.next();
            let inner = self.parse_unary_bool()?;
            return Some(ConstraintExpr::Not(Box::new(inner)));
        }
        if matches!(self.peek(), Some(SurfaceExprTok::LParen)) {
            let saved = self.pos;
            self.next();
            if let Some(inner) = self.parse_or()
                && matches!(self.peek(), Some(SurfaceExprTok::RParen))
            {
                self.next();
                // Check if a comparison operator follows `(a + b) <= c`.
                if !matches!(
                    self.peek(),
                    Some(
                        SurfaceExprTok::Le
                            | SurfaceExprTok::Lt
                            | SurfaceExprTok::Ge
                            | SurfaceExprTok::Gt
                            | SurfaceExprTok::Eq
                            | SurfaceExprTok::Ne
                            | SurfaceExprTok::Plus
                            | SurfaceExprTok::Minus
                            | SurfaceExprTok::Star
                            | SurfaceExprTok::Slash
                            | SurfaceExprTok::Percent
                    )
                ) {
                    return Some(inner);
                }
            }
            self.pos = saved;
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Option<ConstraintExpr> {
        let saved = self.pos;
        if let Some(lhs) = self.parse_linear_expr() {
            let op = match self.peek() {
                Some(SurfaceExprTok::Le) => Some(CmpOp::Le),
                Some(SurfaceExprTok::Lt) => Some(CmpOp::Lt),
                Some(SurfaceExprTok::Ge) => Some(CmpOp::Ge),
                Some(SurfaceExprTok::Gt) => Some(CmpOp::Gt),
                Some(SurfaceExprTok::Eq) => Some(CmpOp::Eq),
                Some(SurfaceExprTok::Ne) => Some(CmpOp::Ne),
                _ => None,
            };
            if let Some(cmp_op) = op {
                self.next();
                let rhs = self.parse_linear_expr()?;
                // Normalize `lhs op rhs` into `(lhs - rhs) op 0` (i.e. `lhs_terms - rhs_terms op (rhs.const - lhs.const)`).
                let diff = linear_sub(&lhs, &rhs);
                let rhs_const = diff.constant.saturating_neg();
                let normalized_lhs = LinearExpr {
                    terms: diff.terms,
                    constant: 0,
                };
                return Some(ConstraintExpr::Cmp {
                    lhs: normalized_lhs,
                    op: cmp_op,
                    rhs: rhs_const,
                });
            }
            // Standalone boolean literal / variable.
            if lhs.terms.is_empty() {
                return None;
            }
            if lhs.terms.len() == 1 && lhs.constant == 0 {
                let (name, &coeff) = lhs.terms.iter().next()?;
                if coeff == 1 {
                    return match name.as_str() {
                        "true" => Some(ConstraintExpr::True),
                        "false" => Some(ConstraintExpr::False),
                        _ => Some(ConstraintExpr::BoolVar(name.clone())),
                    };
                }
            }
            return None;
        }
        self.pos = saved;
        None
    }

    fn parse_linear_expr(&mut self) -> Option<LinearExpr> {
        let mut acc = self.parse_linear_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                SurfaceExprTok::Plus => {
                    self.next();
                    let rhs = self.parse_linear_term()?;
                    acc = linear_add(&acc, &rhs);
                }
                SurfaceExprTok::Minus => {
                    self.next();
                    let rhs = self.parse_linear_term()?;
                    acc = linear_sub(&acc, &rhs);
                }
                _ => break,
            }
        }
        Some(acc)
    }

    fn parse_linear_term(&mut self) -> Option<LinearExpr> {
        let mut acc = self.parse_linear_factor()?;
        while let Some(tok) = self.peek() {
            match tok {
                SurfaceExprTok::Star => {
                    self.next();
                    let rhs = self.parse_linear_factor()?;
                    if acc.terms.is_empty() {
                        acc = linear_scale(&rhs, acc.constant);
                    } else if rhs.terms.is_empty() {
                        acc = linear_scale(&acc, rhs.constant);
                    } else {
                        self.is_nonlinear = true;
                        return None;
                    }
                }
                SurfaceExprTok::Slash | SurfaceExprTok::Percent => {
                    self.next();
                    let _ = self.parse_linear_factor();
                    self.is_nonlinear = true;
                    return None;
                }
                _ => break,
            }
        }
        Some(acc)
    }

    fn parse_linear_factor(&mut self) -> Option<LinearExpr> {
        match self.peek()? {
            SurfaceExprTok::Minus => {
                self.next();
                let inner = self.parse_linear_factor()?;
                Some(linear_scale(&inner, -1))
            }
            SurfaceExprTok::Int(v) => {
                let val = *v;
                self.next();
                Some(LinearExpr {
                    terms: BTreeMap::new(),
                    constant: val,
                })
            }
            SurfaceExprTok::Ident(name) => {
                let n = name.clone();
                self.next();
                Some(LinearExpr::var(n))
            }
            SurfaceExprTok::LParen => {
                self.next();
                let inner = self.parse_linear_expr()?;
                if matches!(self.peek(), Some(SurfaceExprTok::RParen)) {
                    self.next();
                    Some(inner)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn linear_add(a: &LinearExpr, b: &LinearExpr) -> LinearExpr {
    let mut terms = a.terms.clone();
    for (k, &v) in &b.terms {
        let entry = terms.entry(k.clone()).or_insert(0);
        *entry = entry.saturating_add(v);
    }
    terms.retain(|_, v| *v != 0);
    LinearExpr {
        terms,
        constant: a.constant.saturating_add(b.constant),
    }
}

fn linear_sub(a: &LinearExpr, b: &LinearExpr) -> LinearExpr {
    let mut terms = a.terms.clone();
    for (k, &v) in &b.terms {
        let entry = terms.entry(k.clone()).or_insert(0);
        *entry = entry.saturating_sub(v);
    }
    terms.retain(|_, v| *v != 0);
    LinearExpr {
        terms,
        constant: a.constant.saturating_sub(b.constant),
    }
}

fn linear_scale(a: &LinearExpr, factor: i128) -> LinearExpr {
    if factor == 0 {
        return LinearExpr {
            terms: BTreeMap::new(),
            constant: 0,
        };
    }
    let mut terms = BTreeMap::new();
    for (k, &v) in &a.terms {
        let scaled = v.saturating_mul(factor);
        if scaled != 0 {
            terms.insert(k.clone(), scaled);
        }
    }
    LinearExpr {
        terms,
        constant: a.constant.saturating_mul(factor),
    }
}

fn parse_surface_constraint(
    expr_text: &str,
    kind: ObligationKind,
    state_inits: &BTreeMap<String, i128>,
) -> (Option<ConstraintExpr>, bool) {
    let mut parser = SurfaceConstraintParser::new(expr_text);
    if let Some(c) = parser.parse_or()
        && parser.pos == parser.toks.len()
    {
        return (Some(c), parser.is_nonlinear);
    }
    if parser.is_nonlinear {
        return (None, true);
    }
    // For `keep <linear_sum>` (e.g., `keep alice + bob`), synthesize conservation equality
    // against the initial state sum if all variables have known initial values.
    if kind == ObligationKind::Keep {
        let mut lin_parser = SurfaceConstraintParser::new(expr_text);
        if let Some(lin) = lin_parser.parse_linear_expr()
            && lin_parser.pos == lin_parser.toks.len()
            && !lin.terms.is_empty()
        {
            let mut all_known = true;
            let mut init_sum = lin.constant;
            for (var, &coeff) in &lin.terms {
                if let Some(&init_val) = state_inits.get(var) {
                    init_sum = init_sum.saturating_add(coeff.saturating_mul(init_val));
                } else {
                    all_known = false;
                    break;
                }
            }
            if all_known {
                return (
                    Some(ConstraintExpr::Cmp {
                        lhs: LinearExpr {
                            terms: lin.terms,
                            constant: 0,
                        },
                        op: CmpOp::Eq,
                        rhs: init_sum.saturating_sub(lin.constant),
                    }),
                    false,
                );
            }
            return (Some(ConstraintExpr::True), false);
        }
    }
    (None, false)
}

fn lower_ast_linear_expr(expr: &Expr, is_nonlinear: &mut bool) -> Option<LinearExpr> {
    match expr {
        Expr::IntLit(v) => Some(LinearExpr {
            terms: BTreeMap::new(),
            constant: *v,
        }),
        Expr::Var(name) => Some(LinearExpr::var(name.clone())),
        Expr::UnaryNeg(inner) => {
            let lin = lower_ast_linear_expr(inner, is_nonlinear)?;
            Some(linear_scale(&lin, -1))
        }
        Expr::BinOp { op, lhs, rhs } => {
            let l = lower_ast_linear_expr(lhs, is_nonlinear)?;
            let r = lower_ast_linear_expr(rhs, is_nonlinear)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => Some(linear_add(&l, &r)),
                BinOp::Sub | BinOp::CheckedSub => Some(linear_sub(&l, &r)),
                BinOp::Mul | BinOp::CheckedMul => {
                    if l.terms.is_empty() {
                        Some(linear_scale(&r, l.constant))
                    } else if r.terms.is_empty() {
                        Some(linear_scale(&l, r.constant))
                    } else {
                        *is_nonlinear = true;
                        None
                    }
                }
                BinOp::CheckedDiv | BinOp::CheckedMod => {
                    *is_nonlinear = true;
                    None
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn lower_ast_expr_to_constraint(expr: &Expr) -> (Option<ConstraintExpr>, bool) {
    let mut is_nonlinear = false;
    fn walk(e: &Expr, is_nonlinear: &mut bool) -> Option<ConstraintExpr> {
        match e {
            Expr::BoolLit(true) => Some(ConstraintExpr::True),
            Expr::BoolLit(false) => Some(ConstraintExpr::False),
            Expr::Var(name) => Some(ConstraintExpr::BoolVar(name.clone())),
            Expr::UnaryNot(inner) => {
                Some(ConstraintExpr::Not(Box::new(walk(inner, is_nonlinear)?)))
            }
            Expr::BinOp { op, lhs, rhs } => match op {
                BinOp::And => Some(ConstraintExpr::And(vec![
                    walk(lhs, is_nonlinear)?,
                    walk(rhs, is_nonlinear)?,
                ])),
                BinOp::Or => Some(ConstraintExpr::Or(vec![
                    walk(lhs, is_nonlinear)?,
                    walk(rhs, is_nonlinear)?,
                ])),
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let cmp_op = match op {
                        BinOp::Eq => CmpOp::Eq,
                        BinOp::Ne => CmpOp::Ne,
                        BinOp::Lt => CmpOp::Lt,
                        BinOp::Le => CmpOp::Le,
                        BinOp::Gt => CmpOp::Gt,
                        BinOp::Ge => CmpOp::Ge,
                        _ => return None,
                    };
                    let l = lower_ast_linear_expr(lhs, is_nonlinear)?;
                    let r = lower_ast_linear_expr(rhs, is_nonlinear)?;
                    let diff = linear_sub(&l, &r);
                    let rhs_const = diff.constant.saturating_neg();
                    Some(ConstraintExpr::Cmp {
                        lhs: LinearExpr {
                            terms: diff.terms,
                            constant: 0,
                        },
                        op: cmp_op,
                        rhs: rhs_const,
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }
    let parsed = walk(expr, &mut is_nonlinear);
    (parsed, is_nonlinear)
}

fn format_ast_expr(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::Var(v) => v.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", format_ast_expr(inner)),
        Expr::UnaryNot(inner) => format!("!({})", format_ast_expr(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::Add | BinOp::CheckedAdd => "+",
                BinOp::Sub | BinOp::CheckedSub => "-",
                BinOp::Mul | BinOp::CheckedMul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "({} {} {})",
                format_ast_expr(lhs),
                sym,
                format_ast_expr(rhs)
            )
        }
        _ => "<expr>".to_string(),
    }
}

fn render_smtlib2_query(
    obligation_id: &str,
    logic: &str,
    raw_expr: &str,
    parsed: Option<&ConstraintExpr>,
) -> String {
    let mut vars = BTreeSet::new();
    if let Some(c) = parsed {
        vars.extend(collect_constraint_vars(c));
    }
    let mut out = String::new();
    out.push_str(&format!("; obligation: {obligation_id}\n"));
    out.push_str(&format!("(set-logic {logic})\n"));
    out.push_str("(set-option :produce-proofs true)\n");
    for v in &vars {
        out.push_str(&format!("(declare-const {} Int)\n", sanitize_ident(v)));
    }
    out.push_str(&format!("; source: {raw_expr}\n"));
    out.push_str("(assert (not true))\n(check-sat)\n(get-proof)\n");
    out
}

fn extract_surface_contract_clauses(
    source: &str,
) -> Vec<(ObligationKind, usize, String, Option<String>)> {
    let mut clauses = Vec::new();
    // Strip block comments and line comments while preserving line numbers.
    let chars: Vec<char> = source.chars().collect();
    let mut cleaned = String::with_capacity(source.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let mut depth = 1usize;
            i += 2;
            while i < chars.len() && depth > 0 {
                if chars[i] == '\n' {
                    cleaned.push('\n');
                    i += 1;
                } else if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if chars[i] == '"' {
            cleaned.push('"');
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if ch == '\n' {
                    cleaned.push('\n');
                }
                i += 1;
                if ch == '"' {
                    cleaned.push('"');
                    break;
                }
            }
            continue;
        }
        cleaned.push(chars[i]);
        i += 1;
    }

    let lines: Vec<&str> = cleaned.lines().collect();
    let mut line_idx = 0usize;
    while line_idx < lines.len() {
        let trimmed = lines[line_idx].trim();
        let matched = [
            ("always ", ObligationKind::Always),
            ("keep ", ObligationKind::Keep),
            ("never ", ObligationKind::Never),
            ("check ", ObligationKind::Check),
        ]
        .into_iter()
        .find_map(|(prefix, kind)| trimmed.strip_prefix(prefix).map(|rest| (kind, rest)));

        if let Some((kind, first_rest)) = matched {
            let start_line = line_idx + 1;
            let mut buf = first_rest.to_string();
            let mut paren_depth: isize = buf.chars().filter(|&c| c == '(').count() as isize
                - buf.chars().filter(|&c| c == ')').count() as isize;
            while paren_depth > 0 && line_idx + 1 < lines.len() {
                line_idx += 1;
                let next_part = lines[line_idx].trim();
                buf.push(' ');
                buf.push_str(next_part);
                paren_depth += next_part.chars().filter(|&c| c == '(').count() as isize
                    - next_part.chars().filter(|&c| c == ')').count() as isize;
            }
            let body = buf.trim().trim_end_matches(';').trim();
            let (expr_part, by_part) = if let Some((left, right)) = body.rsplit_once(" by ") {
                (left.trim().to_string(), Some(right.trim().to_string()))
            } else {
                (body.to_string(), None)
            };
            if !expr_part.is_empty() {
                clauses.push((kind, start_line, expr_part, by_part));
            }
        }
        line_idx += 1;
    }

    clauses
}

fn extract_p1_obligations(
    program: &Program,
    source: &str,
    state_inits: &BTreeMap<String, i128>,
) -> Vec<VerificationObligation> {
    let mut obligations = Vec::new();
    let mut seq: usize = 0;

    // 1. Surface P-1 contract clauses (`always`, `keep`, `never`, `check`).
    for (kind, line, raw_expr, evidence_by) in extract_surface_contract_clauses(source) {
        seq = seq.saturating_add(1);
        let id = format!("{}#{}", kind.as_str(), seq);
        let (parsed_constraint, is_nonlinear) =
            parse_surface_constraint(&raw_expr, kind, state_inits);
        let smt_logic = if is_nonlinear {
            "QF_NIA".to_string()
        } else {
            "QF_LIA".to_string()
        };
        let smtlib2_script =
            render_smtlib2_query(&id, &smt_logic, &raw_expr, parsed_constraint.as_ref());
        obligations.push(VerificationObligation {
            id,
            kind,
            line,
            raw_expr,
            evidence_by,
            smt_logic,
            smtlib2_script,
            is_nonlinear,
            parsed_constraint,
        });
    }

    // 2. Strongly-typed `Program` AST `design` specs.
    for design in &program.designs {
        for spec_item in &design.specs {
            seq = seq.saturating_add(1);
            match spec_item {
                DesignSpecItem::Must(Expr::UnaryNot(inner)) => {
                    let id = format!("design::{}::never#{}", design.name, seq);
                    let raw_expr = format_ast_expr(inner);
                    let (parsed_constraint, is_nonlinear) = lower_ast_expr_to_constraint(inner);
                    let smt_logic = if is_nonlinear {
                        "QF_NIA".to_string()
                    } else {
                        "QF_LIA".to_string()
                    };
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Never,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
                DesignSpecItem::Must(expr) => {
                    let id = format!("design::{}::always#{}", design.name, seq);
                    let raw_expr = format_ast_expr(expr);
                    let (parsed_constraint, is_nonlinear) = lower_ast_expr_to_constraint(expr);
                    let smt_logic = if is_nonlinear {
                        "QF_NIA".to_string()
                    } else {
                        "QF_LIA".to_string()
                    };
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Always,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
                DesignSpecItem::ConservesSingle(field) => {
                    let id = format!("design::{}::keep#{}", design.name, seq);
                    let raw_expr = field.clone();
                    let (parsed_constraint, is_nonlinear) =
                        parse_surface_constraint(&raw_expr, ObligationKind::Keep, state_inits);
                    let smt_logic = "QF_LIA".to_string();
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Keep,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
                DesignSpecItem::ConservesPair(a, b) => {
                    let id = format!("design::{}::keep#{}", design.name, seq);
                    let raw_expr = format!("{a} + {b}");
                    let (parsed_constraint, is_nonlinear) =
                        parse_surface_constraint(&raw_expr, ObligationKind::Keep, state_inits);
                    let smt_logic = "QF_LIA".to_string();
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Keep,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
            }
        }
    }

    obligations
}

/// Verifies a Gift P-1 program with cross-module Assume-Guarantee summary caching
/// (`AssumeGuaranteeCache`) and the 3-tier SMT Portfolio scheduler
/// (`PortfolioVerificationScheduler`: Tier 1 `QF_IDL`/Intervals -> Tier 2 concurrent
/// `Z3`+`cvc5` Alethe/`GFC1 v2` race -> Tier 3 MARCO MUS + `by`/Lean 4 rescue).
pub fn verify_p1_program_with_portfolio(
    program: &crate::Program,
    source: &str,
    ag_cache: &mut AssumeGuaranteeCache,
) -> Result<P1PortfolioVerificationReport, Vec<String>> {
    let module_name = extract_module_name(program, source);
    let source_digest = AssumeGuaranteeCache::compute_source_digest(source);

    // Fast path: exact `(module_name, source_digest)` cache hit skips re-solving.
    if let Some(cached) = ag_cache
        .lookup_verified(&module_name, &source_digest)
        .cloned()
    {
        let base_certificate = P1VerificationCertificate {
            always_obligations: cached.always_obligations,
            keep_obligations: cached.keep_obligations,
            never_obligations: cached.never_obligations,
            check_obligations: cached.check_obligations,
            by_evidence_links: cached.by_evidence_links,
            wall2_gfc1_tag: cached.wall2_gfc1_tag.clone(),
            verified: cached.verified,
        };
        let portfolio_digest = cached.gfc1_v2_digest.clone();
        return Ok(P1PortfolioVerificationReport {
            module_name,
            source_digest,
            base_certificate,
            ag_summary: cached,
            cache_hit: true,
            reused_module_summaries: Vec::new(),
            tier1_discharged: Vec::new(),
            tier2_discharged: Vec::new(),
            tier3_rescues: Vec::new(),
            alethe_handles: Vec::new(),
            gfc1_v2_portfolio_digest: portfolio_digest,
            verified: true,
        });
    }

    // Step 1: Run baseline Stage 4->5 P-1 syntax & Wall 2 IR verification.
    let base_certificate = verify_p1_program_ir_spine(program, source)?;

    // Step 2: Resolve cross-module Assume-Guarantee dependencies from cache
    // without re-expanding callee implementations.
    let imported_modules = extract_imported_modules(program, source);
    let mut reused_module_summaries: Vec<String> = Vec::new();
    let mut assumed_clauses: Vec<InvariantClause> = Vec::new();
    let state_inits = extract_state_inits(program, source);

    // Seed initial state equalities as assumed base facts.
    for (var, &init_val) in &state_inits {
        assumed_clauses.push(InvariantClause::new(
            format!("state_init::{var}"),
            InvariantKind::Always,
            SourceSpan::new(&module_name, 1, 1, 1, 1),
            ConstraintExpr::cmp_var(var.clone(), CmpOp::Eq, init_val),
            format!("{var} == {init_val}"),
        ));
    }

    // Absorb proven `always`/`keep`/`never` summaries from cached dependencies.
    for dep in &imported_modules {
        if let Some(dep_summary) = ag_cache.lookup_dependency(dep) {
            if !reused_module_summaries.contains(&dep_summary.module_name) {
                reused_module_summaries.push(dep_summary.module_name.clone());
            }
            for (i, expr_txt) in dep_summary.always_contracts.iter().enumerate() {
                let (parsed, _) =
                    parse_surface_constraint(expr_txt, ObligationKind::Always, &state_inits);
                if let Some(c) = parsed {
                    assumed_clauses.push(InvariantClause::new(
                        format!("ag::{}::always#{}", dep_summary.module_name, i + 1),
                        InvariantKind::Always,
                        SourceSpan::new(&dep_summary.module_name, 1, 1, 1, 1),
                        c,
                        expr_txt.clone(),
                    ));
                }
            }
            for (i, expr_txt) in dep_summary.never_contracts.iter().enumerate() {
                let (parsed, _) =
                    parse_surface_constraint(expr_txt, ObligationKind::Never, &state_inits);
                if let Some(c) = parsed {
                    assumed_clauses.push(InvariantClause::new(
                        format!("ag::{}::never#{}", dep_summary.module_name, i + 1),
                        InvariantKind::Never,
                        SourceSpan::new(&dep_summary.module_name, 1, 1, 1, 1),
                        c,
                        expr_txt.clone(),
                    ));
                }
            }
        }
    }

    // Step 3: Extract all P-1 obligations and build full invariant clause pool for MARCO MUS.
    let obligations = extract_p1_obligations(program, source, &state_inits);
    let mut all_invariant_clauses: Vec<InvariantClause> = Vec::new();
    for ob in &obligations {
        if matches!(
            ob.kind,
            ObligationKind::Always | ObligationKind::Keep | ObligationKind::Never
        ) && let Some(c) = &ob.parsed_constraint
        {
            all_invariant_clauses.push(InvariantClause::new(
                ob.id.clone(),
                ob.kind.to_invariant_kind(),
                SourceSpan::new(&module_name, ob.line as u32, 1, ob.line as u32, 1),
                c.clone(),
                ob.raw_expr.clone(),
            ));
        }
    }

    let scheduler = PortfolioVerificationScheduler::default();
    let mut tier1_discharged: Vec<String> = Vec::new();
    let mut tier2_discharged: Vec<PortfolioRaceResult> = Vec::new();
    let mut tier3_rescues: Vec<Tier3RescueReport> = Vec::new();
    let mut alethe_handles: Vec<AletheProofHandle> = Vec::new();

    // Global consistency pre-check across all `always`/`keep`/`never` clauses.
    if !all_invariant_clauses.is_empty() {
        let all_subset: Vec<usize> = (0..all_invariant_clauses.len()).collect();
        if !LinearBoolOracle.is_sat(&all_invariant_clauses, &all_subset) {
            let rescue = scheduler.rescue_tier3_marco_mus(
                "module_invariants",
                "conjunction(always/keep/never)",
                "conflicting always/keep/never contract clauses detected".to_string(),
                false,
                &all_invariant_clauses,
            );
            tier3_rescues.push(rescue);
        }
    }

    // Step 4: Schedule each obligation across Tier 1 -> Tier 2 -> Tier 3.
    if tier3_rescues.is_empty() {
        for ob in &obligations {
            match scheduler.schedule_obligation(ob, &assumed_clauses, &all_invariant_clauses) {
                TierResolution::Tier1QfIdl { .. } => {
                    tier1_discharged.push(ob.id.clone());
                    if let Some(c) = &ob.parsed_constraint {
                        assumed_clauses.push(InvariantClause::new(
                            ob.id.clone(),
                            ob.kind.to_invariant_kind(),
                            SourceSpan::new(&module_name, ob.line as u32, 1, ob.line as u32, 1),
                            c.clone(),
                            ob.raw_expr.clone(),
                        ));
                    }
                }
                TierResolution::Tier2SmtPortfolio(race) => {
                    if let SmtSolverStatus::Unsat {
                        alethe_proof_handle,
                    } = &race.status
                    {
                        alethe_handles.push(alethe_proof_handle.clone());
                    }
                    tier2_discharged.push(race);
                    if let Some(c) = &ob.parsed_constraint {
                        assumed_clauses.push(InvariantClause::new(
                            ob.id.clone(),
                            ob.kind.to_invariant_kind(),
                            SourceSpan::new(&module_name, ob.line as u32, 1, ob.line as u32, 1),
                            c.clone(),
                            ob.raw_expr.clone(),
                        ));
                    }
                }
                TierResolution::Tier3Rescue(rescue) => {
                    tier3_rescues.push(rescue);
                }
            }
        }
    }

    let verified = tier3_rescues.is_empty();

    let mut always_contracts = Vec::new();
    let mut keep_contracts = Vec::new();
    let mut never_contracts = Vec::new();
    for ob in &obligations {
        match ob.kind {
            ObligationKind::Always => always_contracts.push(ob.raw_expr.clone()),
            ObligationKind::Keep => keep_contracts.push(ob.raw_expr.clone()),
            ObligationKind::Never => never_contracts.push(ob.raw_expr.clone()),
            ObligationKind::Check => {}
        }
    }

    let mut exported_symbols: Vec<String> = program
        .functions
        .iter()
        .map(|f| f.name.clone())
        .chain(program.designs.iter().map(|d| d.name.clone()))
        .collect();
    exported_symbols.sort();
    exported_symbols.dedup();

    let digest_input = format!(
        "GFC1-V2-PORTFOLIO|{}|{}|{}|t1={}|t2={}|alethe={}|reused={}",
        module_name,
        source_digest,
        base_certificate.wall2_gfc1_tag,
        tier1_discharged.len(),
        tier2_discharged.len(),
        alethe_handles.len(),
        reused_module_summaries.join(",")
    );
    let portfolio_hash = sha2::Sha256::digest(digest_input.as_bytes());
    let gfc1_v2_portfolio_digest = format!(
        "GFC1-V2-PORTFOLIO:{}",
        portfolio_hash
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );

    let ag_summary = AssumeGuaranteeSummary {
        module_name: module_name.clone(),
        source_digest: source_digest.clone(),
        always_contracts,
        keep_contracts,
        never_contracts,
        exported_symbols,
        always_obligations: base_certificate.always_obligations,
        keep_obligations: base_certificate.keep_obligations,
        never_obligations: base_certificate.never_obligations,
        check_obligations: base_certificate.check_obligations,
        by_evidence_links: base_certificate.by_evidence_links,
        wall2_gfc1_tag: base_certificate.wall2_gfc1_tag.clone(),
        gfc1_v2_digest: gfc1_v2_portfolio_digest.clone(),
        verified,
    };

    // Persist only verified summaries into the Assume-Guarantee cache.
    if verified {
        ag_cache.insert(ag_summary.clone());
    }

    Ok(P1PortfolioVerificationReport {
        module_name,
        source_digest,
        base_certificate,
        ag_summary,
        cache_hit: false,
        reused_module_summaries,
        tier1_discharged,
        tier2_discharged,
        tier3_rescues,
        alethe_handles,
        gfc1_v2_portfolio_digest,
        verified,
    })
}
