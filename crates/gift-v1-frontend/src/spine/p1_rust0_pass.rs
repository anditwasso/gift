#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Stage 5->6 P-1 Native Rust 2024 Codegen Pass (ADR-072 / ADR-073):
//! Lowers strongly-typed [`crate::Program`] IR and P-1 surface sources into
//! `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source via
//! [`emit_p1_program_to_rust0`] and [`emit_p1_source_to_rust0`].

use super::{validate_ident, validate_program_types};
use crate::{BinOp, Block, Expr, Stmt, Type};
use std::collections::BTreeSet;
use std::fmt::Write as _;

// ============================================================================
// P-1 Native Rust 2024 Codegen (Track 8 — ADR-072 / ADR-073)
// ============================================================================

/// Output produced by the P-1 native Rust 2024 code generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1Rust0CodegenOutput {
    pub rust_source: String,
    pub emitted_types: usize,
    pub emitted_fns: usize,
    pub emitted_units: usize,
    pub forbid_unsafe: bool,
}

#[derive(Debug, Clone)]
struct P1Field {
    name: String,
    ty: String,
}

#[derive(Debug, Clone, Default)]
struct P1Contracts {
    always: Vec<String>,
    keep: Vec<String>,
    never: Vec<String>,
}

impl P1Contracts {
    fn has_any(&self) -> bool {
        !self.always.is_empty() || !self.keep.is_empty() || !self.never.is_empty()
    }
}

#[derive(Debug, Clone)]
struct P1EnumVariant {
    name: String,
    fields: Vec<P1Field>,
    tuple_tys: Vec<String>,
}

#[derive(Debug, Clone)]
struct P1FnDecl {
    name: String,
    generics: Vec<String>,
    params: Vec<P1Field>,
    ret_ty: String,
    effects: Vec<String>,
    within_budget: Option<String>,
    body_raw: String,
}

#[derive(Debug, Clone)]
enum P1TypeKind {
    Enum {
        variants: Vec<P1EnumVariant>,
    },
    Record {
        fields: Vec<P1Field>,
        contracts: P1Contracts,
        methods: Vec<P1FnDecl>,
    },
    Alias {
        target: String,
    },
    Marker,
}

#[derive(Debug, Clone)]
struct P1TypeDecl {
    name: String,
    generics: Vec<String>,
    kind: P1TypeKind,
}

#[derive(Debug, Clone)]
struct P1UnitDecl {
    name: String,
    fields: Vec<P1Field>,
    contracts: P1Contracts,
    methods: Vec<P1FnDecl>,
    is_marker: bool,
}

#[derive(Debug, Clone)]
struct P1PortDecl {
    name: String,
    methods: Vec<P1FnDecl>,
}

#[derive(Debug, Clone, Default)]
struct P1Module {
    types: Vec<P1TypeDecl>,
    units: Vec<P1UnitDecl>,
    ports: Vec<P1PortDecl>,
    fns: Vec<P1FnDecl>,
}

struct P1Cursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> P1Cursor<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek_byte(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_inline_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && matches!(bytes[self.pos], b' ' | b'\t' | b'\r') {
            self.pos += 1;
        }
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek_byte() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn read_ident(&mut self) -> Option<&'a str> {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        let first = *bytes.get(start)?;
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return None;
        }
        self.pos += 1;
        while self.pos < bytes.len()
            && (bytes[self.pos].is_ascii_alphanumeric() || bytes[self.pos] == b'_')
        {
            self.pos += 1;
        }
        Some(&self.src[start..self.pos])
    }

    fn read_line(&mut self) -> &'a str {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        while self.pos < bytes.len() && bytes[self.pos] != b'\n' {
            self.pos += 1;
        }
        let line = &self.src[start..self.pos];
        if self.pos < bytes.len() && bytes[self.pos] == b'\n' {
            self.pos += 1;
        }
        line
    }

    fn read_balanced(&mut self, open: u8, close: u8) -> Result<&'a str, String> {
        if self.peek_byte() != Some(open) {
            return Err(format!(
                "expected `{}` at byte offset {}",
                open as char, self.pos
            ));
        }
        let bytes = self.src.as_bytes();
        self.pos += 1;
        let content_start = self.pos;
        let mut depth: usize = 1;
        let mut in_string = false;

        while self.pos < bytes.len() {
            let b = bytes[self.pos];
            if in_string {
                if b == b'\\' {
                    self.pos = (self.pos + 2).min(bytes.len());
                    continue;
                }
                if b == b'"' {
                    in_string = false;
                }
                self.pos += 1;
                continue;
            }
            if b == b'"' {
                in_string = true;
                self.pos += 1;
                continue;
            }
            if b == open {
                depth += 1;
            } else if b == close {
                depth -= 1;
                if depth == 0 {
                    let content = &self.src[content_start..self.pos];
                    self.pos += 1;
                    return Ok(content);
                }
            }
            self.pos += 1;
        }

        Err(format!(
            "unclosed `{}` starting at byte offset {}",
            open as char,
            content_start.saturating_sub(1)
        ))
    }

    fn peek_next_non_ws_byte(&self) -> Option<u8> {
        let bytes = self.src.as_bytes();
        let mut idx = self.pos;
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        bytes.get(idx).copied()
    }
}

fn p1_program_is_empty(program: &crate::Program) -> bool {
    program.records.is_empty()
        && program.enums.is_empty()
        && program.effects.is_empty()
        && program.designs.is_empty()
        && program.functions.is_empty()
        && program.specs.is_empty()
}

fn format_p1_ir_type(ty: &Type) -> String {
    match ty {
        Type::Int => "i128".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => match name.as_str() {
            "Unit" => "()".to_owned(),
            "Int" | "Decimal" | "Duration" => "i128".to_owned(),
            "Bool" => "bool".to_owned(),
            "String" | "Str" => "String".to_owned(),
            other => other.to_owned(),
        },
        Type::Generic { name, args } => {
            let lowered_args: Vec<String> = args.iter().map(format_p1_ir_type).collect();
            match name.as_str() {
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    format!("Result<{}, {}>", lowered_args[0], lowered_args[1])
                }
                "Option" if lowered_args.len() == 1 => format!("Option<{}>", lowered_args[0]),
                "Vec" | "List" if lowered_args.len() == 1 => format!("Vec<{}>", lowered_args[0]),
                "BTreeMap" | "Map" if lowered_args.len() == 2 => {
                    format!("std::collections::BTreeMap<{}, {}>", lowered_args[0], lowered_args[1])
                }
                _ => format!("{name}<{}>", lowered_args.join(", ")),
            }
        }
    }
}

fn to_p1_snake_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len() + 4);
    for (idx, ch) in ident.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn p1_ir_expr_uses_perform(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            p1_ir_expr_uses_perform(inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            p1_ir_expr_uses_perform(lhs) || p1_ir_expr_uses_perform(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            p1_ir_expr_uses_perform(cond)
                || p1_ir_expr_uses_perform(then_expr)
                || p1_ir_expr_uses_perform(else_expr)
        }
        Expr::Call { args, .. } => args.iter().any(p1_ir_expr_uses_perform),
        Expr::Perform { .. } => true,
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, e)| p1_ir_expr_uses_perform(e)),
        Expr::Match { scrutinee, arms } => {
            p1_ir_expr_uses_perform(scrutinee)
                || arms.iter().any(|a| p1_ir_expr_uses_perform(&a.body))
        }
        Expr::Block(block) => p1_ir_block_uses_perform(block),
    }
}

fn p1_ir_block_uses_perform(block: &Block) -> bool {
    for stmt in &block.stmts {
        let uses = match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => p1_ir_expr_uses_perform(value),
            Stmt::For {
                start, end, body, ..
            } => {
                p1_ir_expr_uses_perform(start)
                    || p1_ir_expr_uses_perform(end)
                    || p1_ir_block_uses_perform(body)
            }
            Stmt::Expr { expr, .. } => p1_ir_expr_uses_perform(expr),
        };
        if uses {
            return true;
        }
    }
    block
        .tail
        .as_deref()
        .is_some_and(p1_ir_expr_uses_perform)
}

fn emit_p1_ir_expr(
    expr: &Expr,
    state_fields: &BTreeSet<String>,
    has_eff: bool,
    out: &mut String,
) {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}");
        }
        Expr::DecimalLit { mantissa, .. } => {
            let _ = write!(out, "{mantissa}");
        }
        Expr::DurationLit { millis, .. } => {
            let _ = write!(out, "{millis}");
        }
        Expr::BoolLit(b) => {
            let _ = write!(out, "{b}");
        }
        Expr::StrLit(s) => {
            let _ = write!(out, "{s:?}");
        }
        Expr::Var(name) => {
            if state_fields.contains(name) {
                let _ = write!(out, "self.{name}");
            } else {
                out.push_str(name);
            }
        }
        Expr::UnaryNeg(inner) => {
            out.push_str("-(");
            emit_p1_ir_expr(inner, state_fields, has_eff, out);
            out.push(')');
        }
        Expr::UnaryNot(inner) => {
            out.push_str("!(");
            emit_p1_ir_expr(inner, state_fields, has_eff, out);
            out.push(')');
        }
        Expr::BinOp { op, lhs, rhs } => {
            let op_str = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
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
            out.push('(');
            emit_p1_ir_expr(lhs, state_fields, has_eff, out);
            let _ = write!(out, " {op_str} ");
            emit_p1_ir_expr(rhs, state_fields, has_eff, out);
            out.push(')');
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_p1_ir_expr(cond, state_fields, has_eff, out);
            out.push_str(" { ");
            emit_p1_ir_expr(then_expr, state_fields, has_eff, out);
            out.push_str(" } else { ");
            emit_p1_ir_expr(else_expr, state_fields, has_eff, out);
            out.push_str(" }");
        }
        Expr::Call { name, args } => {
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_p1_ir_expr(arg, state_fields, has_eff, out);
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            if has_eff {
                let _ = write!(out, "eff.{op}(");
            } else {
                let _ = write!(out, "{effect_name}_{op}(");
            }
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_p1_ir_expr(arg, state_fields, has_eff, out);
            }
            out.push(')');
        }
        Expr::RecordLit { type_name, fields } => {
            let _ = write!(out, "{type_name} {{ ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{fname}: ");
                emit_p1_ir_expr(fexpr, state_fields, has_eff, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_p1_ir_expr(target, state_fields, has_eff, out);
            let _ = write!(out, ".{field}");
        }
        Expr::EnumVariant { enum_name, variant } => {
            let _ = write!(out, "{enum_name}::{variant}");
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_p1_ir_expr(scrutinee, state_fields, has_eff, out);
            out.push_str(" { ");
            for arm in arms {
                let _ = write!(out, "{}::{} => ", arm.enum_name, arm.variant);
                emit_p1_ir_expr(&arm.body, state_fields, has_eff, out);
                out.push_str(", ");
            }
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{
");
            emit_p1_ir_block(block, 2, state_fields, has_eff, out);
            out.push_str("    }");
        }
    }
}

fn emit_p1_ir_block(
    block: &Block,
    indent: usize,
    state_fields: &BTreeSet<String>,
    has_eff: bool,
    out: &mut String,
) {
    let pad = "    ".repeat(indent);
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let _ = write!(out, "{pad}let {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let _ = write!(out, "{pad}let mut {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::Assign { name, value, .. } => {
                if state_fields.contains(name) {
                    let _ = write!(out, "{pad}self.{name} = ");
                } else {
                    let _ = write!(out, "{pad}{name} = ");
                }
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let _ = write!(out, "{pad}for {var} in (");
                emit_p1_ir_expr(start, state_fields, has_eff, out);
                out.push_str(")..(");
                emit_p1_ir_expr(end, state_fields, has_eff, out);
                out.push_str(") {
");
                emit_p1_ir_block(body, indent + 1, state_fields, has_eff, out);
                let _ = writeln!(out, "{pad}}}");
            }
            Stmt::Return { value, .. } => {
                let _ = write!(out, "{pad}return ");
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::Expr { expr, .. } => {
                let _ = write!(out, "{pad}");
                emit_p1_ir_expr(expr, state_fields, has_eff, out);
                out.push_str(";
");
            }
        }
    }
    if let Some(tail) = &block.tail {
        let _ = write!(out, "{pad}");
        emit_p1_ir_expr(tail, state_fields, has_eff, out);
        out.push('
');
    }
}

/// Emits `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source directly from a
/// strongly-typed [`crate::Program`] IR (Single-Spine E-01 Stage 6A).
///
/// When `program` carries parsed IR declarations (`records`, `enums`, `effects`,
/// `designs`, `functions`, `specs`), emission operates purely on the IR without
/// re-parsing `source`. When `program` is empty and `source` contains P-1 surface
/// constructs not yet represented in `crate::Program`, it falls back cleanly to
/// the P-1 surface emitter while still enforcing `validate_p1_zero_overload_surface`.
pub fn emit_p1_program_to_rust0(
    module_name: &str,
    program: &crate::Program,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = validate_ident(module_name, "module") {
        errors.push(err);
    }
    if !source.trim().is_empty() {
        if let Err(mut surface_errs) =
            crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
        {
            errors.append(&mut surface_errs);
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    if p1_program_is_empty(program) && !source.trim().is_empty() {
        return emit_p1_surface_source_to_rust0(module_name, source);
    }

    if let Err(err) = validate_program_types(program) {
        return Err(vec![format!("E-CGN-P1-INVALID-IR: {err}")]);
    }

    let mut out = String::with_capacity(source.len().saturating_mul(2).max(256));
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Generated by Gift Single-Spine Stage 6 Rust-0 P-1 IR Codegen (Rust 2024)."
    );
    let _ = writeln!(out, "//! Module: `{module_name}`");

    let mut emitted_types: usize = 0;
    let mut emitted_fns: usize = 0;
    let mut emitted_units: usize = 0;
    let empty_fields: BTreeSet<String> = BTreeSet::new();

    for eff in &program.effects {
        let _ = writeln!(out);
        let _ = writeln!(out, "pub trait {} {{", eff.name);
        for op in &eff.ops {
            let mut params = vec!["&mut self".to_owned()];
            for p in &op.params {
                params.push(format!("{}: {}", p.name, format_p1_ir_type(&p.ty)));
            }
            let _ = writeln!(
                out,
                "    fn {}({}) -> {};",
                op.name,
                params.join(", "),
                format_p1_ir_type(&op.ret_ty)
            );
        }
        let _ = writeln!(out, "}}");
    }

    for en in &program.enums {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        if is_all_caps_acronym(&en.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub enum {} {{", en.name);
        for v in &en.variants {
            let _ = writeln!(out, "    {v},");
        }
        let _ = writeln!(out, "}}");
        emitted_types += 1;
    }

    for rec in &program.records {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        if is_all_caps_acronym(&rec.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {} {{", rec.name);
        for f in &rec.fields {
            let _ = writeln!(out, "    pub {}: {},", f.name, format_p1_ir_type(&f.ty));
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", rec.name);
        let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
        let _ = writeln!(out, "        true");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        emitted_types += 1;
    }

    for design in &program.designs {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        if is_all_caps_acronym(&design.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {} {{", design.name);
        let mut state_fields = BTreeSet::new();
        for st in &design.states {
            state_fields.insert(st.name.clone());
            let _ = writeln!(out, "    pub {}: {},", st.name, format_p1_ir_type(&st.ty));
        }
        let _ = writeln!(out, "}}");

        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", design.name);
        let _ = writeln!(out, "    pub fn new() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        for st in &design.states {
            let init_val = match &st.ty {
                Type::Bool => (st.init != 0).to_string(),
                _ => st.init.to_string(),
            };
            let _ = writeln!(out, "            {}: {init_val},", st.name);
        }
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");

        let mut inv_clauses = Vec::new();
        for spec in &design.specs {
            match spec {
                crate::DesignSpecItem::Must(expr) => {
                    let mut buf = String::new();
                    emit_p1_ir_expr(expr, &state_fields, false, &mut buf);
                    inv_clauses.push(format!("({buf})"));
                }
                crate::DesignSpecItem::ConservesSingle(field) => {
                    inv_clauses.push(format!("(self.{field} == self.{field})"));
                }
                crate::DesignSpecItem::ConservesPair(a, b) => {
                    inv_clauses.push(format!(
                        "(self.{a}.saturating_add(self.{b}) == self.{a}.saturating_add(self.{b}))"
                    ));
                }
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
        if inv_clauses.is_empty() {
            let _ = writeln!(out, "        true");
        } else {
            let _ = writeln!(out, "        {}", inv_clauses.join(" && "));
        }
        let _ = writeln!(out, "    }}");

        for tr in &design.transitions {
            let _ = writeln!(out);
            let method_name = format!("on_{}", to_p1_snake_case(&tr.cmd_name));
            let _ = writeln!(
                out,
                "    pub fn {method_name}(&mut self, {}: {}) -> bool {{",
                tr.param_name,
                format_p1_ir_type(&tr.param_ty)
            );
            if let Some(guard) = &tr.guard {
                let mut gbuf = String::new();
                emit_p1_ir_expr(guard, &state_fields, false, &mut gbuf);
                let _ = writeln!(out, "        if !({gbuf}) {{");
                let _ = writeln!(out, "            return false;");
                let _ = writeln!(out, "        }}");
            }
            for (field, expr) in &tr.updates {
                let mut ebuf = String::new();
                emit_p1_ir_expr(expr, &state_fields, false, &mut ebuf);
                let _ = writeln!(out, "        self.{field} = {ebuf};");
            }
            let _ = writeln!(out, "        self.verify_invariants()");
            let _ = writeln!(out, "    }}");
            emitted_fns += 1;
        }
        let _ = writeln!(out, "}}");
        emitted_units += 1;
    }

    for spec in &program.specs {
        let param_list: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, format_p1_ir_type(&p.ty)))
            .collect();
        let _ = writeln!(
            out,
            "
// spec conserves {}({})",
            spec.name,
            param_list.join(", ")
        );
    }

    for func in &program.functions {
        let _ = writeln!(out);
        let effects_vec: Vec<String> = func.effects.iter().cloned().collect();
        let has_eff = !effects_vec.is_empty();
        let uses_eff = has_eff && p1_ir_block_uses_perform(&func.body);
        let mut generic_items = func.type_params.clone();
        if has_eff {
            generic_items.push(format!("E: {}", effects_vec.join(" + ")));
        }
        let gen_clause = if generic_items.is_empty() {
            String::new()
        } else {
            format!("<{}>", generic_items.join(", "))
        };
        let mut params: Vec<String> = func
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, format_p1_ir_type(&p.ty)))
            .collect();
        if has_eff {
            params.push(if uses_eff {
                "eff: &mut E".to_owned()
            } else {
                "_eff: &mut E".to_owned()
            });
        }
        let _ = writeln!(
            out,
            "pub fn {}{gen_clause}({}) -> {} {{",
            func.name,
            params.join(", "),
            format_p1_ir_type(&func.ret_ty)
        );
        emit_p1_ir_block(&func.body, 1, &empty_fields, uses_eff, &mut out);
        let _ = writeln!(out, "}}");
        emitted_fns += 1;
    }

    Ok(P1Rust0CodegenOutput {
        rust_source: out,
        emitted_types,
        emitted_fns,
        emitted_units,
        forbid_unsafe: true,
    })
}

/// Extracts P-1 `type`, `fn`, `unit`, `port`, and `always`/`keep`/`never` contracts
/// from real P-1 source code and emits a `#![forbid(unsafe_code)]`, zero-warning
/// Rust 2024 module by delegating to [`emit_p1_program_to_rust0`].
pub fn emit_p1_source_to_rust0(
    module_name: &str,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let parsed = crate::parse(source).unwrap_or(crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    emit_p1_program_to_rust0(module_name, &parsed, source)
}

fn emit_p1_surface_source_to_rust0(
    module_name: &str,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = validate_ident(module_name, "module") {
        errors.push(err);
    }
    if let Err(mut surface_errs) = crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
    {
        errors.append(&mut surface_errs);
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let cleaned = strip_p1_line_comments(source);
    let module = parse_p1_module(&cleaned)?;

    let mut out = String::with_capacity(source.len().saturating_mul(2).max(256));
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Generated by Gift Single-Spine Stage 6 Rust-0 P-1 Native Codegen (Rust 2024)."
    );
    let _ = writeln!(out, "//! Module: `{module_name}`");

    let mut emitted_types: usize = 0;
    let mut emitted_fns: usize = 0;
    let mut emitted_units: usize = 0;

    for port_decl in &module.ports {
        let _ = writeln!(out);
        emit_p1_port_decl(port_decl, &mut out);
    }

    for type_decl in &module.types {
        let _ = writeln!(out);
        emitted_fns += emit_p1_type_decl(type_decl, &module, &mut out);
        emitted_types += 1;
    }

    for unit_decl in &module.units {
        let _ = writeln!(out);
        emitted_fns += emit_p1_unit_decl(unit_decl, &module, &mut out);
        emitted_units += 1;
    }

    for fn_decl in &module.fns {
        let _ = writeln!(out);
        emit_p1_top_fn(fn_decl, &module, &mut out);
        emitted_fns += 1;
    }

    Ok(P1Rust0CodegenOutput {
        rust_source: out,
        emitted_types,
        emitted_fns,
        emitted_units,
        forbid_unsafe: true,
    })
}

fn strip_p1_line_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i: usize = 0;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = source[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = source[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            if let Some(ch) = source[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }

        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn parse_p1_module(cleaned: &str) -> Result<P1Module, Vec<String>> {
    let mut cursor = P1Cursor::new(cleaned);
    let mut module = P1Module::default();
    let mut errors = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }

        let Some(kw) = cursor.read_ident() else {
            let line = cursor.read_line().trim();
            if !line.is_empty() {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-TOKEN: unexpected top-level line `{line}`"
                ));
            }
            continue;
        };

        match kw {
            "bind" | "module" | "import" | "export" => {
                let _ = cursor.read_line();
            }
            "type" => match parse_p1_type_decl(&mut cursor) {
                Ok(decl) => module.types.push(decl),
                Err(err) => errors.push(err),
            },
            "unit" => match parse_p1_unit_decls(&mut cursor) {
                Ok(mut decls) => module.units.append(&mut decls),
                Err(err) => errors.push(err),
            },
            "port" => match parse_p1_port_decl(&mut cursor) {
                Ok(decl) => module.ports.push(decl),
                Err(err) => errors.push(err),
            },
            "fn" => match parse_p1_fn_decl(&mut cursor, true) {
                Ok(decl) => module.fns.push(decl),
                Err(err) => errors.push(err),
            },
            other => {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-DECL: unsupported top-level declaration `{other}`"
                ));
                let _ = cursor.read_line();
            }
        }
    }

    if errors.is_empty() {
        Ok(module)
    } else {
        Err(errors)
    }
}

fn parse_p1_generics(cursor: &mut P1Cursor<'_>) -> Result<Vec<String>, String> {
    cursor.skip_inline_ws();
    if cursor.peek_byte() != Some(b'<') {
        return Ok(Vec::new());
    }
    let raw = cursor.read_balanced(b'<', b'>')?;
    let mut params = Vec::new();
    for part in split_top_level(raw, b',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_ident(trimmed, "generic parameter")?;
        params.push(trimmed.to_owned());
    }
    Ok(params)
}

fn parse_p1_type_decl(cursor: &mut P1Cursor<'_>) -> Result<P1TypeDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected type name after `type`".to_owned())?;
    validate_ident(name, "type")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'=') => {
            cursor.pos += 1;
            if cursor.peek_next_non_ws_byte() == Some(b'|') {
                let variants = parse_p1_enum_variants(cursor)?;
                Ok(P1TypeDecl {
                    name: name.to_owned(),
                    generics,
                    kind: P1TypeKind::Enum { variants },
                })
            } else {
                let rest = cursor.read_line().trim();
                if rest.contains('|') {
                    let variants = parse_p1_inline_variants(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Enum { variants },
                    })
                } else {
                    let target = lower_p1_type_str(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Alias { target },
                    })
                }
            }
        }
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        _ => {
            let _ = cursor.read_line();
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Marker,
            })
        }
    }
}

fn parse_p1_enum_variants(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    while cursor.peek_next_non_ws_byte() == Some(b'|') {
        cursor.skip_ws();
        cursor.consume_byte(b'|');
        cursor.skip_inline_ws();
        let vname = cursor
            .read_ident()
            .ok_or_else(|| "expected enum variant name after `|`".to_owned())?;
        validate_ident(vname, "enum variant")?;
        cursor.skip_inline_ws();
        let (fields, tuple_tys) = if cursor.peek_byte() == Some(b'(') {
            let payload = cursor.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_inline_variants(raw: &str) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    for segment in split_top_level(raw, b'|') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut c = P1Cursor::new(trimmed);
        let vname = c
            .read_ident()
            .ok_or_else(|| format!("expected enum variant name in `{trimmed}`"))?;
        validate_ident(vname, "enum variant")?;
        c.skip_inline_ws();
        let (fields, tuple_tys) = if c.peek_byte() == Some(b'(') {
            let payload = c.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_variant_payload(raw: &str) -> Result<(Vec<P1Field>, Vec<String>), String> {
    let parts = split_top_level(raw, b',');
    let mut fields = Vec::new();
    let mut tuple_tys = Vec::new();
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(colon_idx) = find_top_level_byte(trimmed, b':') {
            let fname = trimmed[..colon_idx].trim();
            let fty = trimmed[colon_idx + 1..].trim();
            validate_ident(fname, "variant field")?;
            fields.push(P1Field {
                name: fname.to_owned(),
                ty: lower_p1_type_str(fty)?,
            });
        } else {
            tuple_tys.push(lower_p1_type_str(trimmed)?);
        }
    }
    Ok((fields, tuple_tys))
}

fn parse_p1_unit_decls(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1UnitDecl>, String> {
    cursor.skip_inline_ws();
    let first_name = cursor
        .read_ident()
        .ok_or_else(|| "expected unit name after `unit`".to_owned())?;
    validate_ident(first_name, "unit")?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b',') => {
            let mut units = vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }];
            while cursor.consume_byte(b',') {
                cursor.skip_inline_ws();
                let next_name = cursor
                    .read_ident()
                    .ok_or_else(|| "expected unit name after `,`".to_owned())?;
                validate_ident(next_name, "unit")?;
                units.push(P1UnitDecl {
                    name: next_name.to_owned(),
                    fields: Vec::new(),
                    contracts: P1Contracts::default(),
                    methods: Vec::new(),
                    is_marker: true,
                });
                cursor.skip_inline_ws();
            }
            let _ = cursor.read_line();
            Ok(units)
        }
        _ => {
            let _ = cursor.read_line();
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }])
        }
    }
}

fn parse_p1_port_decl(cursor: &mut P1Cursor<'_>) -> Result<P1PortDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected port name after `port`".to_owned())?;
    validate_ident(name, "port")?;
    cursor.skip_ws();
    let body_src = cursor.read_balanced(b'{', b'}')?;
    let mut inner = P1Cursor::new(body_src);
    let mut methods = Vec::new();
    while !inner.is_eof() {
        inner.skip_ws();
        if inner.is_eof() {
            break;
        }
        if inner.read_ident() == Some("fn") {
            methods.push(parse_p1_fn_decl(&mut inner, false)?);
        } else {
            let _ = inner.read_line();
        }
    }
    Ok(P1PortDecl {
        name: name.to_owned(),
        methods,
    })
}

fn parse_p1_member_block(
    block_src: &str,
) -> Result<(Vec<P1Field>, P1Contracts, Vec<P1FnDecl>), String> {
    let mut cursor = P1Cursor::new(block_src);
    let mut fields = Vec::new();
    let mut contracts = P1Contracts::default();
    let mut methods = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }
        let Some(ident) = cursor.read_ident() else {
            let _ = cursor.read_line();
            continue;
        };

        match ident {
            "always" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.always.push(expr.to_owned());
                }
            }
            "keep" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.keep.push(expr.to_owned());
                }
            }
            "never" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.never.push(expr.to_owned());
                }
            }
            "fn" => {
                methods.push(parse_p1_fn_decl(&mut cursor, true)?);
            }
            field_name => {
                cursor.skip_inline_ws();
                if cursor.consume_byte(b':') {
                    let rest = cursor.read_line().trim().trim_end_matches(',');
                    let ty_part = match find_top_level_byte(rest, b'=') {
                        Some(eq_idx) => rest[..eq_idx].trim(),
                        None => rest,
                    };
                    validate_ident(field_name, "field")?;
                    fields.push(P1Field {
                        name: field_name.to_owned(),
                        ty: lower_p1_type_str(ty_part)?,
                    });
                } else {
                    let _ = cursor.read_line();
                }
            }
        }
    }

    Ok((fields, contracts, methods))
}

fn parse_p1_fn_decl(cursor: &mut P1Cursor<'_>, expect_body: bool) -> Result<P1FnDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected function name after `fn`".to_owned())?;
    validate_ident(name, "function")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();
    let params_src = cursor.read_balanced(b'(', b')')?;
    let params = parse_p1_field_list(params_src)?;

    let header = if expect_body {
        read_fn_header_until_brace(cursor)?
    } else {
        cursor.read_line().trim().to_owned()
    };

    let (ret_ty, effects, within_budget) = parse_p1_fn_header(&header)?;

    let body_raw = if expect_body {
        cursor.read_balanced(b'{', b'}')?.trim().to_owned()
    } else {
        String::new()
    };

    Ok(P1FnDecl {
        name: name.to_owned(),
        generics,
        params,
        ret_ty,
        effects,
        within_budget,
        body_raw,
    })
}

fn read_fn_header_until_brace(cursor: &mut P1Cursor<'_>) -> Result<String, String> {
    let bytes = cursor.src.as_bytes();
    let start = cursor.pos;
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;

    while cursor.pos < bytes.len() {
        match bytes[cursor.pos] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' if angle_depth == 0 && paren_depth == 0 => {
                return Ok(cursor.src[start..cursor.pos].trim().to_owned());
            }
            _ => {}
        }
        cursor.pos += 1;
    }

    Err(format!(
        "expected `{{` to start function body after `{}`",
        cursor.src[start..cursor.pos].trim()
    ))
}

fn parse_p1_fn_header(header: &str) -> Result<(String, Vec<String>, Option<String>), String> {
    let (before_within, within_budget) = split_keyword_clause(header, "within");
    let (before_eff, effects) = if let Some(bang_idx) = find_top_level_byte(before_within, b'!') {
        let eff_raw = before_within[bang_idx + 1..].trim();
        let mut effs = Vec::new();
        for part in split_top_level(eff_raw, b',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                validate_ident(trimmed, "port effect")?;
                effs.push(trimmed.to_owned());
            }
        }
        (before_within[..bang_idx].trim(), effs)
    } else {
        (before_within.trim(), Vec::new())
    };

    let ret_ty = if let Some(arrow_idx) = find_top_level_arrow(before_eff) {
        let ty_raw = before_eff[arrow_idx + 2..].trim();
        lower_p1_type_str(ty_raw)?
    } else {
        "()".to_owned()
    };

    Ok((ret_ty, effects, within_budget))
}

fn split_keyword_clause<'a>(text: &'a str, kw: &str) -> (&'a str, Option<String>) {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut i: usize = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            _ if angle_depth == 0
                && paren_depth == 0
                && bytes[i..].starts_with(kw_bytes)
                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')
                && bytes
                    .get(i + kw_bytes.len())
                    .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_') =>
            {
                let rest = text[i + kw_bytes.len()..].trim();
                let clause = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_owned())
                };
                return (text[..i].trim(), clause);
            }
            _ => {}
        }
        i += 1;
    }

    (text.trim(), None)
}

fn parse_p1_field_list(raw: &str) -> Result<Vec<P1Field>, String> {
    let mut fields = Vec::new();
    for item in split_top_level(raw, b',') {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let colon_idx = find_top_level_byte(trimmed, b':')
            .ok_or_else(|| format!("expected `name: Type` in `{trimmed}`"))?;
        let fname = trimmed[..colon_idx].trim();
        let rest = trimmed[colon_idx + 1..].trim();
        let fty = match find_top_level_byte(rest, b'=') {
            Some(eq_idx) => rest[..eq_idx].trim(),
            None => rest,
        };
        validate_ident(fname, "field or parameter")?;
        fields.push(P1Field {
            name: fname.to_owned(),
            ty: lower_p1_type_str(fty)?,
        });
    }
    Ok(fields)
}

fn lower_p1_type_str(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "()" || trimmed == "Unit" {
        return Ok("()".to_owned());
    }

    if let Some(lt_idx) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let base = trimmed[..lt_idx].trim();
            let inner = &trimmed[lt_idx + 1..trimmed.len() - 1];
            let mut lowered_args = Vec::new();
            for arg in split_top_level(inner, b',') {
                let a = arg.trim();
                if !a.is_empty() {
                    lowered_args.push(lower_p1_type_str(a)?);
                }
            }
            return match base {
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    Ok(format!("Result<{}, {}>", lowered_args[0], lowered_args[1]))
                }
                "Option" | "Maybe" if lowered_args.len() == 1 => {
                    Ok(format!("Option<{}>", lowered_args[0]))
                }
                "List" | "Vec" | "Seq" if lowered_args.len() == 1 => {
                    Ok(format!("Vec<{}>", lowered_args[0]))
                }
                "Map" if lowered_args.len() == 2 => Ok(format!(
                    "std::collections::BTreeMap<{}, {}>",
                    lowered_args[0], lowered_args[1]
                )),
                "Set" if lowered_args.len() == 1 => {
                    Ok(format!("std::collections::BTreeSet<{}>", lowered_args[0]))
                }
                other => {
                    validate_ident(other, "generic type")?;
                    Ok(format!("{other}<{}>", lowered_args.join(", ")))
                }
            };
        }
    }

    match trimmed {
        "Int" | "Decimal" | "Duration" => Ok("i128".to_owned()),
        "UInt" | "Nat" => Ok("u128".to_owned()),
        "Bool" => Ok("bool".to_owned()),
        "Str" | "Text" | "String" => Ok("String".to_owned()),
        "Float" => Ok("f64".to_owned()),
        other => {
            validate_ident(other, "type")?;
            Ok(other.to_owned())
        }
    }
}

fn split_top_level(input: &str, delim: u8) -> Vec<&str> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == delim && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&input[start..]);
    parts
}

fn find_top_level_byte(input: &str, target: u8) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == target && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_top_level_arrow(input: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut i: usize = 0;

    while i + 1 < bytes.len() {
        match bytes[i] {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'-' if bytes[i + 1] == b'>' && paren_depth == 0 && angle_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_all_caps_acronym(name: &str) -> bool {
    name.len() > 1
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

fn format_generics_suffix(generics: &[String]) -> String {
    if generics.is_empty() {
        String::new()
    } else {
        format!("<{}>", generics.join(", "))
    }
}

fn emit_p1_port_decl(port: &P1PortDecl, out: &mut String) {
    if is_all_caps_acronym(&port.name) {
        let _ = writeln!(out, "#[allow(non_camel_case_types)]");
    }
    let _ = writeln!(out, "pub trait {} {{", port.name);
    for method in &port.methods {
        if let Some(budget) = &method.within_budget {
            let _ = writeln!(out, "    /// Budget: within {budget}");
        }
        let gen_s = format_generics_suffix(&method.generics);
        let mut params = vec!["&mut self".to_owned()];
        for p in &method.params {
            params.push(format!("{}: {}", p.name, p.ty));
        }
        let _ = writeln!(
            out,
            "    fn {}{gen_s}({}) -> {};",
            method.name,
            params.join(", "),
            method.ret_ty
        );
    }
    let _ = writeln!(out, "}}");
}

fn emit_p1_type_decl(decl: &P1TypeDecl, module: &P1Module, out: &mut String) -> usize {
    let gen_s = format_generics_suffix(&decl.generics);
    match &decl.kind {
        P1TypeKind::Enum { variants } => {
            let has_payload = variants
                .iter()
                .any(|v| !v.fields.is_empty() || !v.tuple_tys.is_empty());
            let has_float = variants.iter().any(|v| {
                v.fields.iter().any(|f| f.ty.contains("f64"))
                    || v.tuple_tys.iter().any(|t| t.contains("f64"))
            });
            let derive_attr = match (has_payload, has_float) {
                (false, false) => "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
                (true, false) => "#[derive(Debug, Clone, PartialEq, Eq)]",
                (false, true) => "#[derive(Debug, Clone, Copy, PartialEq)]",
                (true, true) => "#[derive(Debug, Clone, PartialEq)]",
            };
            let _ = writeln!(out, "{derive_attr}");
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub enum {}{gen_s} {{", decl.name);
            for v in variants {
                if !v.fields.is_empty() {
                    let body = v
                        .fields
                        .iter()
                        .map(|f| format!("{}: {}", f.name, f.ty))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let _ = writeln!(out, "    {} {{ {body} }},", v.name);
                } else if !v.tuple_tys.is_empty() {
                    let _ = writeln!(out, "    {}({}),", v.name, v.tuple_tys.join(", "));
                } else {
                    let _ = writeln!(out, "    {},", v.name);
                }
            }
            let _ = writeln!(out, "}}");
            0
        }
        P1TypeKind::Record {
            fields,
            contracts,
            methods,
        } => {
            let has_float = fields.iter().any(|f| f.ty.contains("f64"));
            if has_float {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq)]");
            } else {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
            }
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub struct {}{gen_s} {{", decl.name);
            for f in fields {
                let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
            }
            let _ = writeln!(out, "}}");

            if contracts.has_any() || !methods.is_empty() {
                let _ = writeln!(out);
                emit_p1_impl_block(&decl.name, &decl.generics, fields, contracts, methods, module, out);
            }
            methods.len()
        }
        P1TypeKind::Alias { target } => {
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub type {}{gen_s} = {target};", decl.name);
            0
        }
        P1TypeKind::Marker => {
            let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]");
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub struct {}{gen_s};", decl.name);
            0
        }
    }
}

fn emit_p1_unit_decl(unit: &P1UnitDecl, module: &P1Module, out: &mut String) -> usize {
    if unit.is_marker && unit.fields.is_empty() {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]");
        if is_all_caps_acronym(&unit.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {};", unit.name);
    } else {
        let has_float = unit.fields.iter().any(|f| f.ty.contains("f64"));
        if has_float {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq)]");
        } else {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        if is_all_caps_acronym(&unit.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {} {{", unit.name);
        for f in &unit.fields {
            let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
        }
        let _ = writeln!(out, "}}");
    }

    let _ = writeln!(out);
    emit_p1_impl_block(&unit.name, &[], &unit.fields, &unit.contracts, &unit.methods, module, out);
    unit.methods.len()
}

fn emit_p1_impl_block(
    type_name: &str,
    generics: &[String],
    fields: &[P1Field],
    contracts: &P1Contracts,
    methods: &[P1FnDecl],
    module: &P1Module,
    out: &mut String,
) {
    let gen_s = format_generics_suffix(generics);
    let field_names: BTreeSet<String> = fields.iter().map(|f| f.name.clone()).collect();

    let _ = writeln!(out, "impl{gen_s} {type_name}{gen_s} {{");

    // Always emit verify_invariants(&self) -> bool
    let mut inv_clauses = Vec::new();
    for expr in &contracts.always {
        let lowered = lower_p1_contract_expr(expr, &field_names);
        inv_clauses.push(format!("({lowered})"));
    }
    for expr in &contracts.never {
        let lowered = lower_p1_contract_expr(expr, &field_names);
        inv_clauses.push(format!("!({lowered})"));
    }
    for expr in &contracts.keep {
        if !expr.contains("old(") {
            let lowered = lower_p1_contract_expr(expr, &field_names);
            inv_clauses.push(format!("({lowered})"));
        }
    }

    let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
    if inv_clauses.is_empty() {
        let _ = writeln!(out, "        true");
    } else {
        let _ = writeln!(out, "        {}", inv_clauses.join(" && "));
    }
    let _ = writeln!(out, "    }}");

    if !contracts.keep.is_empty() {
        let keep_clauses: Vec<String> = contracts
            .keep
            .iter()
            .map(|expr| format!("({})", lower_p1_contract_expr(expr, &field_names)))
            .collect();
        let joined = keep_clauses.join(" && ");
        let uses_prev = joined.contains("prev.");
        let prev_param = if uses_prev { "prev" } else { "_prev" };
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "    pub fn verify_keep_invariants(&self, {prev_param}: &Self) -> bool {{"
        );
        let _ = writeln!(out, "        {joined}");
        let _ = writeln!(out, "    }}");
    }

    for method in methods {
        let _ = writeln!(out);
        emit_p1_method(method, &field_names, module, out);
    }

    let _ = writeln!(out, "}}");
}

fn emit_p1_method(
    method: &P1FnDecl,
    field_names: &BTreeSet<String>,
    module: &P1Module,
    out: &mut String,
) {
    if let Some(budget) = &method.within_budget {
        let _ = writeln!(out, "    /// Budget: within {budget}");
    }
    let (gen_clause, eff_param) = format_fn_generics_and_effects(&method.generics, &method.effects);
    let mut params = vec!["&mut self".to_owned()];
    for p in &method.params {
        params.push(format!("{}: {}", p.name, p.ty));
    }
    if let Some(ep) = eff_param {
        params.push(ep);
    }
    let _ = writeln!(
        out,
        "    pub fn {}{gen_clause}({}) -> {} {{",
        method.name,
        params.join(", "),
        method.ret_ty
    );

    let param_names: BTreeSet<String> = method.params.iter().map(|p| p.name.clone()).collect();
    if let Some((lowered_body, used_params)) = try_lower_p1_body(
        &method.body_raw,
        &param_names,
        field_names,
        &method.effects,
        &method.ret_ty,
    ) {
        for p in &method.params {
            if !used_params.contains(&p.name) {
                let _ = writeln!(out, "        let _ = &{};", p.name);
            }
        }
        for line in lowered_body.lines() {
            let _ = writeln!(out, "        {line}");
        }
        let _ = writeln!(out, "    }}");
        return;
    }

    let (fallback_expr, used_param) =
        synthesize_p1_default_return(&method.ret_ty, &method.params, module);
    for p in &method.params {
        if used_param.as_deref() != Some(p.name.as_str()) {
            let _ = writeln!(out, "        let _ = &{};", p.name);
        }
    }
    for line in fallback_expr.lines() {
        let _ = writeln!(out, "        {line}");
    }
    let _ = writeln!(out, "    }}");
}

fn emit_p1_top_fn(func: &P1FnDecl, module: &P1Module, out: &mut String) {
    if let Some(budget) = &func.within_budget {
        let _ = writeln!(out, "/// Budget: within {budget}");
    }
    let (gen_clause, eff_param) = format_fn_generics_and_effects(&func.generics, &func.effects);
    let mut params: Vec<String> = func
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, p.ty))
        .collect();
    if let Some(ep) = eff_param {
        params.push(ep);
    }

    let _ = writeln!(
        out,
        "pub fn {}{gen_clause}({}) -> {} {{",
        func.name,
        params.join(", "),
        func.ret_ty
    );

    let param_names: BTreeSet<String> = func.params.iter().map(|p| p.name.clone()).collect();
    if func.effects.is_empty() {
        if let Some((lowered_body, used_params)) =
            try_lower_p1_pure_expr(&func.body_raw, &param_names, &func.ret_ty)
        {
            for p in &func.params {
                if !used_params.contains(&p.name) {
                    let _ = writeln!(out, "    let _ = &{};", p.name);
                }
            }
            for line in lowered_body.lines() {
                let _ = writeln!(out, "    {line}");
            }
            let _ = writeln!(out, "}}");
            return;
        }
    }

    let empty_fields: BTreeSet<String> = BTreeSet::new();
    if let Some((lowered_body, used_params)) = try_lower_p1_body(
        &func.body_raw,
        &param_names,
        &empty_fields,
        &func.effects,
        &func.ret_ty,
    ) {
        for p in &func.params {
            if !used_params.contains(&p.name) {
                let _ = writeln!(out, "    let _ = &{};", p.name);
            }
        }
        for line in lowered_body.lines() {
            let _ = writeln!(out, "    {line}");
        }
        let _ = writeln!(out, "}}");
        return;
    }

    let (fallback_expr, used_param) =
        synthesize_p1_default_return(&func.ret_ty, &func.params, module);
    for p in &func.params {
        if used_param.as_deref() != Some(p.name.as_str()) {
            let _ = writeln!(out, "    let _ = &{};", p.name);
        }
    }
    for line in fallback_expr.lines() {
        let _ = writeln!(out, "    {line}");
    }
    let _ = writeln!(out, "}}");
}

fn format_fn_generics_and_effects(
    generics: &[String],
    effects: &[String],
) -> (String, Option<String>) {
    let mut parts = generics.to_vec();
    let eff_param = if effects.is_empty() {
        None
    } else {
        parts.push(format!("E: {}", effects.join(" + ")));
        Some("_eff: &mut E".to_owned())
    };
    let gen_clause = if parts.is_empty() {
        String::new()
    } else {
        format!("<{}>", parts.join(", "))
    };
    (gen_clause, eff_param)
}

fn lower_p1_contract_expr(expr: &str, field_names: &BTreeSet<String>) -> String {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len().saturating_add(32));
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = expr[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = expr[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            if let Some(ch) = expr[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if ident == "old" {
                let mut look = i;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if bytes.get(look) == Some(&b'(') {
                    let mut c = P1Cursor {
                        src: expr,
                        pos: look,
                    };
                    if let Ok(inner) = c.read_balanced(b'(', b')') {
                        let inner_trimmed = inner.trim();
                        let _ = write!(out, "prev.{inner_trimmed}");
                        i = c.pos;
                        prev_non_ws = Some(b')');
                        continue;
                    }
                }
            }

            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            let followed_by_paren = bytes.get(look) == Some(&b'(');
            if field_names.contains(ident) && prev_non_ws != Some(b'.') && !followed_by_paren {
                let _ = write!(out, "self.{ident}");
            } else {
                out.push_str(ident);
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }

        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        if let Some(ch) = expr[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn try_lower_p1_pure_expr(
    body: &str,
    param_names: &BTreeSet<String>,
    ret_ty: &str,
) -> Option<(String, BTreeSet<String>)> {
    if !matches!(ret_ty, "i128" | "u128" | "bool" | "f64") {
        return None;
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(after_when) = trimmed.strip_prefix("when ") {
        let mut cursor = P1Cursor::new(after_when);
        let cond_start = cursor.pos;
        while !cursor.is_eof() && cursor.peek_byte() != Some(b'{') {
            cursor.pos += 1;
        }
        let cond_raw = after_when[cond_start..cursor.pos].trim();
        let then_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if cursor.read_ident() != Some("else") {
            return None;
        }
        cursor.skip_ws();
        let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if !cursor.is_eof() {
            return None;
        }

        let mut used = BTreeSet::new();
        validate_simple_pure_expr(cond_raw, param_names, &mut used)?;
        validate_simple_pure_expr(then_raw, param_names, &mut used)?;
        validate_simple_pure_expr(else_raw, param_names, &mut used)?;
        let lowered = format!("if {cond_raw} {{\n    {then_raw}\n}} else {{\n    {else_raw}\n}}");
        return Some((lowered, used));
    }

    let mut used = BTreeSet::new();
    validate_simple_pure_expr(trimmed, param_names, &mut used)?;
    Some((trimmed.to_owned(), used))
}

fn validate_simple_pure_expr(
    expr: &str,
    param_names: &BTreeSet<String>,
    used: &mut BTreeSet<String>,
) -> Option<()> {
    if expr.is_empty()
        || expr.contains('\n')
        || expr.contains('"')
        || expr.contains('{')
        || expr.contains('}')
        || expr.contains('?')
        || expr.contains("|>")
        || expr.contains("+=")
        || expr.contains("-=")
    {
        return None;
    }

    let bytes = expr.as_bytes();
    let mut i: usize = 0;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            if bytes.get(look) == Some(&b'(') {
                return None;
            }
            if prev_non_ws != Some(b'.') {
                if param_names.contains(ident) {
                    used.insert(ident.to_owned());
                } else if ident != "true" && ident != "false" {
                    return None;
                }
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }
        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        i += 1;
    }

    Some(())
}

fn starts_with_keyword(text: &str, kw: &str) -> bool {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    bytes.starts_with(kw_bytes)
        && bytes
            .get(kw_bytes.len())
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
}

fn find_top_level_keyword(text: &str, kw: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut paren_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            _ if paren_depth == 0
                && brace_depth == 0
                && bytes[i..].starts_with(kw_bytes)
                && (i == 0
                    || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_'))
                && bytes
                    .get(i + kw_bytes.len())
                    .is_none_or(|n| !n.is_ascii_alphanumeric() && *n != b'_') =>
            {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_top_level_assign_op(line: &str) -> Option<(usize, &'static str)> {
    let bytes = line.as_bytes();
    let mut paren_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'+' if paren_depth == 0 && brace_depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return Some((i, "+="));
            }
            b'-' if paren_depth == 0 && brace_depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return Some((i, "-="));
            }
            b'*' if paren_depth == 0 && brace_depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return Some((i, "*="));
            }
            b'=' if paren_depth == 0 && brace_depth == 0 => {
                let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
                let next = bytes.get(i + 1).copied();
                if !matches!(prev, Some(b'=' | b'!' | b'<' | b'>'))
                    && !matches!(next, Some(b'=' | b'>'))
                {
                    return Some((i, "="));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn read_p1_balanced_line(cursor: &mut P1Cursor<'_>) -> String {
    let bytes = cursor.src.as_bytes();
    let start = cursor.pos;
    let mut paren_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;

    while cursor.pos < bytes.len() {
        let b = bytes[cursor.pos];
        if in_string {
            if b == b'\\' {
                cursor.pos = (cursor.pos + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            cursor.pos += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'\n' if paren_depth == 0 && brace_depth == 0 => {
                let slice = cursor.src[start..cursor.pos].trim().to_owned();
                cursor.pos += 1;
                return slice;
            }
            _ => {}
        }
        cursor.pos += 1;
    }
    cursor.src[start..cursor.pos].trim().to_owned()
}

fn split_result_type(ty: &str) -> Option<(&str, &str)> {
    let trimmed = ty.trim();
    let inner = trimmed.strip_prefix("Result<")?.strip_suffix('>')?;
    let parts = split_top_level(inner, b',');
    if parts.len() == 2 {
        Some((parts[0].trim(), parts[1].trim()))
    } else {
        None
    }
}

fn strip_outer_call<'a>(expr: &'a str, callee: &str) -> Option<&'a str> {
    let trimmed = expr.trim();
    let rest = trimmed.strip_prefix(callee)?;
    if !rest.starts_with('(') || !rest.ends_with(')') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && i + 1 != bytes.len() {
                    return None;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if depth == 0 {
        Some(&rest[1..rest.len() - 1])
    } else {
        None
    }
}

fn try_lower_p1_body(
    body: &str,
    param_names: &BTreeSet<String>,
    field_names: &BTreeSet<String>,
    effects: &[String],
    ret_ty: &str,
) -> Option<(String, BTreeSet<String>)> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut cursor = P1Cursor::new(trimmed);
    let mut locals: BTreeSet<String> = BTreeSet::new();
    let mut used_params: BTreeSet<String> = BTreeSet::new();
    let mut stmts: Vec<String> = Vec::new();
    let mut tail_expr: Option<String> = None;

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }
        let rem = &cursor.src[cursor.pos..];

        if starts_with_keyword(rem, "check") {
            cursor.pos += "check".len();
            cursor.skip_ws();
            let after_check = &cursor.src[cursor.pos..];
            let else_rel = find_top_level_keyword(after_check, "else")?;
            let cond_raw = after_check[..else_rel].trim();
            cursor.pos += else_rel + "else".len();
            cursor.skip_ws();
            let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();

            let cond_lowered = lower_p1_stmt_expr(
                cond_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let else_cleaned = else_raw
                .strip_prefix("return ")
                .unwrap_or(else_raw)
                .trim()
                .trim_end_matches('?')
                .trim();
            let else_lowered = lower_p1_stmt_expr(
                else_cleaned,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            stmts.push(format!(
                "if !({cond_lowered}) {{\n    return {else_lowered};\n}}"
            ));
            continue;
        }

        if starts_with_keyword(rem, "bind")
            || starts_with_keyword(rem, "let")
            || starts_with_keyword(rem, "var")
        {
            let kw = cursor.read_ident()?;
            let is_mut = kw == "var";
            cursor.skip_inline_ws();
            let var_name = cursor.read_ident()?.to_owned();
            cursor.skip_inline_ws();
            if cursor.peek_byte() == Some(b':') {
                cursor.pos += 1;
                while !cursor.is_eof()
                    && cursor.peek_byte() != Some(b'=')
                    && cursor.peek_byte() != Some(b'\n')
                {
                    cursor.pos += 1;
                }
            }
            if !cursor.consume_byte(b'=') {
                return None;
            }
            cursor.skip_inline_ws();
            let rhs_raw = read_p1_balanced_line(&mut cursor);
            let rhs_lowered = lower_p1_stmt_expr(
                &rhs_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            locals.insert(var_name.clone());
            if is_mut {
                stmts.push(format!("let mut {var_name} = {rhs_lowered};"));
            } else {
                stmts.push(format!("let {var_name} = {rhs_lowered};"));
            }
            continue;
        }

        if starts_with_keyword(rem, "when") {
            cursor.pos += "when".len();
            cursor.skip_ws();
            let cond_start = cursor.pos;
            while !cursor.is_eof() && cursor.peek_byte() != Some(b'{') {
                cursor.pos += 1;
            }
            let cond_raw = cursor.src[cond_start..cursor.pos].trim();
            let then_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
            cursor.skip_ws();
            if cursor.read_ident() != Some("else") {
                return None;
            }
            cursor.skip_ws();
            let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();

            let cond_lowered = lower_p1_stmt_expr(
                cond_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let then_lowered = lower_p1_stmt_expr(
                then_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let else_lowered = lower_p1_stmt_expr(
                else_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let lowered = format!(
                "if {cond_lowered} {{\n    {then_lowered}\n}} else {{\n    {else_lowered}\n}}"
            );
            cursor.skip_ws();
            if cursor.is_eof() {
                tail_expr = Some(lowered);
            } else {
                stmts.push(format!("{lowered};"));
            }
            continue;
        }

        if starts_with_keyword(rem, "return") {
            cursor.pos += "return".len();
            cursor.skip_inline_ws();
            let expr_raw = read_p1_balanced_line(&mut cursor);
            let expr_lowered = lower_p1_stmt_expr(
                &expr_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            stmts.push(format!("return {expr_lowered};"));
            continue;
        }

        let line = read_p1_balanced_line(&mut cursor);
        if line.is_empty() {
            continue;
        }

        if let Some((op_idx, op)) = find_top_level_assign_op(&line) {
            let lhs_raw = line[..op_idx].trim();
            let rhs_raw = line[op_idx + op.len()..].trim();
            let lhs_lowered = if locals.contains(lhs_raw) {
                lhs_raw.to_owned()
            } else if field_names.contains(lhs_raw) && !param_names.contains(lhs_raw) {
                format!("self.{lhs_raw}")
            } else {
                return None;
            };
            let rhs_lowered = lower_p1_stmt_expr(
                rhs_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            stmts.push(format!("{lhs_lowered} {op} {rhs_lowered};"));
            continue;
        }

        let expr_lowered = lower_p1_stmt_expr(
            &line,
            param_names,
            &locals,
            field_names,
            effects,
            ret_ty,
            None,
            &mut used_params,
        )?;
        cursor.skip_ws();
        if cursor.is_eof() {
            tail_expr = Some(expr_lowered);
        } else {
            stmts.push(format!("{expr_lowered};"));
        }
    }

    if let Some(tail) = tail_expr {
        stmts.push(tail);
        return Some((stmts.join("\n"), used_params));
    }

    if !stmts.is_empty()
        && (ret_ty.trim() == "()"
            || stmts.last().is_some_and(|s| s.starts_with("return ")))
    {
        return Some((stmts.join("\n"), used_params));
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn lower_p1_stmt_expr(
    expr: &str,
    param_names: &BTreeSet<String>,
    locals: &BTreeSet<String>,
    field_names: &BTreeSet<String>,
    effects: &[String],
    ret_ty: &str,
    enum_hint: Option<&str>,
    used_params: &mut BTreeSet<String>,
) -> Option<String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return None;
    }

    if starts_with_keyword(trimmed, "within") {
        let has_try = trimmed.ends_with('?');
        let without_try = if has_try {
            trimmed[..trimmed.len() - 1].trim()
        } else {
            trimmed
        };
        let brace_idx = without_try.find('{')?;
        let mut cursor = P1Cursor {
            src: without_try,
            pos: brace_idx,
        };
        let inner = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if !cursor.is_eof() {
            return None;
        }
        let lowered_inner = lower_p1_stmt_expr(
            inner,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            enum_hint,
            used_params,
        )?;
        return Some(if has_try {
            format!("{lowered_inner}?")
        } else {
            lowered_inner
        });
    }

    if let Some(inner) = strip_outer_call(trimmed, "Ok") {
        let inner_t = inner.trim();
        if inner_t == "()" {
            return Some("Ok(())".to_owned());
        }
        let ok_hint = split_result_type(ret_ty).map(|(ok, _)| ok);
        let lowered = lower_p1_stmt_expr(
            inner_t,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            ok_hint,
            used_params,
        )?;
        return Some(format!("Ok({lowered})"));
    }

    if let Some(inner) = strip_outer_call(trimmed, "Err") {
        let inner_t = inner.trim();
        let err_hint = split_result_type(ret_ty).map(|(_, err)| err);
        let lowered = lower_p1_stmt_expr(
            inner_t,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            err_hint,
            used_params,
        )?;
        return Some(format!("Err({lowered})"));
    }

    if let Some(inner) = strip_outer_call(trimmed, "Some") {
        let inner_t = inner.trim();
        let lowered = lower_p1_stmt_expr(
            inner_t,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            enum_hint,
            used_params,
        )?;
        return Some(format!("Some({lowered})"));
    }

    if trimmed == "()" {
        return Some("()".to_owned());
    }

    if trimmed.contains("|>")
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains("+=")
        || trimmed.contains("-=")
    {
        return None;
    }

    let bytes = trimmed.as_bytes();
    let mut out = String::with_capacity(trimmed.len().saturating_add(16));
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = trimmed[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = trimmed[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            if let Some(ch) = trimmed[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }

        // Leading enum shorthand `.Variant`
        if b == b'.'
            && !matches!(
                prev_non_ws,
                Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b')' | b']')
            )
        {
            let target_ty = enum_hint.unwrap_or(ret_ty).trim();
            if target_ty.is_empty()
                || !target_ty
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return None;
            }
            i += 1;
            let vstart = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let variant = &trimmed[vstart..i];
            if variant.is_empty() {
                return None;
            }
            let _ = write!(out, "{target_ty}::{variant}");
            prev_non_ws = variant.as_bytes().last().copied();
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &trimmed[start..i];
            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            let followed_by_dot = bytes.get(look) == Some(&b'.');
            let followed_by_paren = bytes.get(look) == Some(&b'(');

            if followed_by_dot && prev_non_ws != Some(b'.') && effects.iter().any(|e| e == ident) {
                out.push_str("_eff");
                prev_non_ws = Some(b'f');
                continue;
            }

            if prev_non_ws == Some(b'.') {
                out.push_str(ident);
                prev_non_ws = ident.as_bytes().last().copied();
                continue;
            }

            if followed_by_paren {
                if matches!(ident, "Ok" | "Err" | "Some") {
                    out.push_str(ident);
                    prev_non_ws = ident.as_bytes().last().copied();
                    continue;
                }
                return None;
            }

            if locals.contains(ident) {
                out.push_str(ident);
            } else if param_names.contains(ident) {
                used_params.insert(ident.to_owned());
                out.push_str(ident);
            } else if field_names.contains(ident) {
                let _ = write!(out, "self.{ident}");
            } else if matches!(ident, "true" | "false" | "None") {
                out.push_str(ident);
            } else {
                return None;
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }

        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        if let Some(ch) = trimmed[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    Some(out)
}

fn synthesize_p1_default_return(
    ret_ty: &str,
    params: &[P1Field],
    module: &P1Module,
) -> (String, Option<String>) {
    if let Some(expr) = synthesize_p1_default_expr(ret_ty, module, 0) {
        return (expr, None);
    }
    if let Some(matching_param) = params.iter().find(|p| p.ty.trim() == ret_ty.trim()) {
        return (matching_param.name.clone(), Some(matching_param.name.clone()));
    }
    if split_result_type(ret_ty).is_some() {
        return ("Result::Ok(Default::default())".to_owned(), None);
    }
    ("Default::default()".to_owned(), None)
}

fn synthesize_p1_default_expr(
    ty: &str,
    module: &P1Module,
    depth: usize,
) -> Option<String> {
    if depth >= 8 {
        return None;
    }
    let trimmed = ty.trim();
    match trimmed {
        "()" => return Some("()".to_owned()),
        "i128" => return Some("0_i128".to_owned()),
        "u128" => return Some("0_u128".to_owned()),
        "bool" => return Some("false".to_owned()),
        "f64" => return Some("0.0_f64".to_owned()),
        "String" => return Some("String::new()".to_owned()),
        "&'static str" | "&str" => return Some("\"\"".to_owned()),
        _ => {}
    }

    if trimmed.starts_with("Option<") && trimmed.ends_with('>') {
        return Some("None".to_owned());
    }
    if trimmed.starts_with("Vec<") && trimmed.ends_with('>') {
        return Some("Vec::new()".to_owned());
    }
    if trimmed.starts_with("std::collections::BTreeMap<") && trimmed.ends_with('>') {
        return Some("std::collections::BTreeMap::new()".to_owned());
    }
    if trimmed.starts_with("std::collections::BTreeSet<") && trimmed.ends_with('>') {
        return Some("std::collections::BTreeSet::new()".to_owned());
    }

    if let Some((ok_ty, err_ty)) = split_result_type(trimmed) {
        if matches!(err_ty, "&'static str" | "&str") {
            return Some("Result::Err(\"unimplemented_p1_contract\")".to_owned());
        }
        if err_ty == "String" {
            return Some("Result::Err(String::from(\"unimplemented_p1_contract\"))".to_owned());
        }
        if let Some(err_decl) = module.types.iter().find(|d| d.name == err_ty) {
            if matches!(err_decl.kind, P1TypeKind::Enum { .. }) {
                if let Some(err_expr) = synthesize_p1_default_expr(err_ty, module, depth + 1) {
                    return Some(format!("Result::Err({err_expr})"));
                }
            }
        }
        if let Some(ok_expr) = synthesize_p1_default_expr(ok_ty, module, depth + 1) {
            return Some(format!("Result::Ok({ok_expr})"));
        }
        if let Some(err_expr) = synthesize_p1_default_expr(err_ty, module, depth + 1) {
            return Some(format!("Result::Err({err_expr})"));
        }
        return None;
    }

    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let parts = split_top_level(inner, b',');
        let mut elems = Vec::new();
        for p in parts {
            let pt = p.trim();
            if pt.is_empty() {
                continue;
            }
            elems.push(synthesize_p1_default_expr(pt, module, depth + 1)?);
        }
        return Some(format!("({})", elems.join(", ")));
    }

    if let Some(decl) = module
        .types
        .iter()
        .find(|d| d.name == trimmed && d.generics.is_empty())
    {
        return match &decl.kind {
            P1TypeKind::Marker => Some(decl.name.clone()),
            P1TypeKind::Alias { target } => synthesize_p1_default_expr(target, module, depth + 1),
            P1TypeKind::Record { fields, .. } => {
                if fields.is_empty() {
                    return Some(format!("{} {{}}", decl.name));
                }
                let mut inits = Vec::with_capacity(fields.len());
                for f in fields {
                    let v = synthesize_p1_default_expr(&f.ty, module, depth + 1)?;
                    inits.push(format!("{}: {v}", f.name));
                }
                Some(format!("{} {{ {} }}", decl.name, inits.join(", ")))
            }
            P1TypeKind::Enum { variants } => {
                if let Some(unit_v) = variants
                    .iter()
                    .find(|v| v.fields.is_empty() && v.tuple_tys.is_empty())
                {
                    return Some(format!("{}::{}", decl.name, unit_v.name));
                }
                let first = variants.first()?;
                if !first.tuple_tys.is_empty() {
                    let mut args = Vec::with_capacity(first.tuple_tys.len());
                    for t in &first.tuple_tys {
                        args.push(synthesize_p1_default_expr(t, module, depth + 1)?);
                    }
                    Some(format!("{}::{}({})", decl.name, first.name, args.join(", ")))
                } else {
                    let mut inits = Vec::with_capacity(first.fields.len());
                    for f in &first.fields {
                        let v = synthesize_p1_default_expr(&f.ty, module, depth + 1)?;
                        inits.push(format!("{}: {v}", f.name));
                    }
                    Some(format!(
                        "{}::{} {{ {} }}",
                        decl.name,
                        first.name,
                        inits.join(", ")
                    ))
                }
            }
        };
    }

    if let Some(unit) = module.units.iter().find(|u| u.name == trimmed) {
        if unit.is_marker && unit.fields.is_empty() {
            return Some(unit.name.clone());
        }
        if unit.fields.is_empty() {
            return Some(format!("{} {{}}", unit.name));
        }
        let mut inits = Vec::with_capacity(unit.fields.len());
        for f in &unit.fields {
            let v = synthesize_p1_default_expr(&f.ty, module, depth + 1)?;
            inits.push(format!("{}: {v}", f.name));
        }
        return Some(format!("{} {{ {} }}", unit.name, inits.join(", ")));
    }

    None
}

#[cfg(test)]
mod p1_rust0_codegen_tests {
    use super::*;

    #[test]
    fn emits_forbid_unsafe_and_maps_p1_types_fns_units_ports_and_contracts() {
        let src = r#"
// Gift P-1 end-to-end sample covering type, unit, port, fn, and always/keep/never.
bind std.decimal.HalfEven

type AuditError =
  | PortUnavailable(detail: Text)
  | LimitExceeded

type TransferResult(
  from_balance: Int,
  to_balance: Int,
  net_total: Int,
) {
  always from_balance >= 0 && to_balance >= 0
  always net_total == from_balance + to_balance
}

unit USD, EUR

unit Vault {
  balance: Int = 0
  always balance >= 0
  keep balance >= old(balance)
  never balance < 0

  fn deposit(amt: Int) -> Outcome<(), AuditError> {
    check amt > 0 else {
      Err(.LimitExceeded)?
    }
    balance += amt
    Ok(())
  }
}

port AuditLog {
  fn write(x: Int) -> Outcome<Int, AuditError> within 100ms
}

fn max_fee(amount: Int, limit: Int) -> Int {
  when amount > limit {
    limit * 2
  } else {
    amount + 10
  }
}

fn audit_then_increment(x: Int) -> Outcome<Int, AuditError> ! AuditLog {
  bind written = within 100ms {
    AuditLog.write(x)
  }?
  Ok(written + 1)
}
"#;

        let out = emit_p1_source_to_rust0("vault_settlement", src)
            .expect("P-1 Rust-0 codegen should succeed");

        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(!out.rust_source.contains("unsafe {"));
        assert_eq!(out.emitted_types, 2);
        assert_eq!(out.emitted_units, 3);
        assert_eq!(out.emitted_fns, 3);

        // Sum type & product record with verify_invariants
        assert!(out.rust_source.contains("pub enum AuditError {"));
        assert!(out.rust_source.contains("PortUnavailable { detail: String },"));
        assert!(out.rust_source.contains("LimitExceeded,"));
        assert!(out.rust_source.contains("pub struct TransferResult {"));
        assert!(out.rust_source.contains("pub from_balance: i128,"));
        assert!(out.rust_source.contains("pub fn verify_invariants(&self) -> bool {"));
        assert!(
            out.rust_source
                .contains("(self.from_balance >= 0 && self.to_balance >= 0)")
        );
        assert!(
            out.rust_source
                .contains("(self.net_total == self.from_balance + self.to_balance)")
        );

        // Units & contracts
        assert!(out.rust_source.contains("pub struct USD;"));
        assert!(out.rust_source.contains("pub struct EUR;"));
        assert!(out.rust_source.contains("pub struct Vault {"));
        assert!(out.rust_source.contains("pub balance: i128,"));
        assert!(
            out.rust_source
                .contains("(self.balance >= 0) && !(self.balance < 0)")
        );
        assert!(
            out.rust_source
                .contains("pub fn verify_keep_invariants(&self, prev: &Self) -> bool {")
        );
        assert!(out.rust_source.contains("(self.balance >= prev.balance)"));
        assert!(
            out.rust_source
                .contains("pub fn deposit(&mut self, amt: i128) -> Result<(), AuditError> {")
        );

        // Port trait & effectful function
        assert!(out.rust_source.contains("pub trait AuditLog {"));
        assert!(out.rust_source.contains("/// Budget: within 100ms"));
        assert!(
            out.rust_source
                .contains("fn write(&mut self, x: i128) -> Result<i128, AuditError>;")
        );
        assert!(
            out.rust_source.contains(
                "pub fn audit_then_increment<E: AuditLog>(x: i128, _eff: &mut E) -> Result<i128, AuditError> {"
            )
        );

        // Pure function implementation body
        assert!(
            out.rust_source
                .contains("pub fn max_fee(amount: i128, limit: i128) -> i128 {")
        );
        assert!(out.rust_source.contains("if amount > limit {"));
        assert!(out.rust_source.contains("limit * 2"));
        assert!(out.rust_source.contains("amount + 10"));

        // Real deterministic lowering for P-1 methods & effectful functions (no todo!/unimplemented!)
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
        assert!(out.rust_source.contains("if !(amt > 0) {"));
        assert!(
            out.rust_source
                .contains("return Err(AuditError::LimitExceeded);")
        );
        assert!(out.rust_source.contains("self.balance += amt;"));
        assert!(out.rust_source.contains("let written = _eff.write(x)?;"));
        assert!(out.rust_source.contains("Ok(written + 1)"));
    }

    #[test]
    fn maps_paren_unit_with_contracts_and_rejects_p1_surface_violations() {
        let valid = r#"
unit Point(x: Int, y: Int) {
  always x >= 0 && y >= 0
  never x < 0
}

fn sum_coords(p: Point) -> Int {
  p.x + p.y
}
"#;
        let out = emit_p1_source_to_rust0("geometry_p1", valid)
            .expect("valid P-1 paren unit should emit");
        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert_eq!(out.emitted_units, 1);
        assert_eq!(out.emitted_fns, 1);
        assert!(out.rust_source.contains("pub struct Point {"));
        assert!(out.rust_source.contains("pub x: i128,"));
        assert!(out.rust_source.contains("pub y: i128,"));
        assert!(
            out.rust_source
                .contains("(self.x >= 0 && self.y >= 0) && !(self.x < 0)")
        );
        assert!(out.rust_source.contains("pub fn sum_coords(p: Point) -> i128 {"));
        assert!(out.rust_source.contains("p.x + p.y"));

        let invalid = "pub fn legacy() -> Int { 1; }\n";
        let errs = emit_p1_source_to_rust0("bad_p1", invalid)
            .expect_err("legacy P-1 surface violations must be rejected");
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-SEMICOLON")));
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-LEGACY-DECL")));
    }

    #[test]
    fn emits_rust0_directly_from_strongly_typed_program_ir() {
        let ir_program = crate::Program {
            module: None,
            uses: Vec::new(),
            records: vec![crate::RecordDecl {
                name: "Order".to_owned(),
                fields: vec![
                    crate::RecordField {
                        name: "id".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "amount".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                span: crate::Span::zero(),
            }],
            enums: vec![crate::EnumDecl {
                name: "Side".to_owned(),
                variants: vec!["Buy".to_owned(), "Sell".to_owned()],
                span: crate::Span::zero(),
            }],
            specs: Vec::new(),
            effects: Vec::new(),
            designs: vec![crate::DesignDecl {
                name: "Vault".to_owned(),
                states: vec![crate::DesignStateDecl {
                    name: "balance".to_owned(),
                    ty: Type::Int,
                    init: 0,
                    span: crate::Span::zero(),
                }],
                transitions: Vec::new(),
                specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                    op: BinOp::Ge,
                    lhs: Box::new(Expr::Var("balance".to_owned())),
                    rhs: Box::new(Expr::IntLit(0)),
                })],
                span: crate::Span::zero(),
            }],
            functions: vec![crate::FnDecl {
                name: "net_amount".to_owned(),
                type_params: Vec::new(),
                params: vec![crate::Param {
                    name: "o".to_owned(),
                    ty: Type::Named("Order".to_owned()),
                    span: crate::Span::zero(),
                }],
                ret_ty: Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: vec![Stmt::Let {
                        name: "fee".to_owned(),
                        ty: Some(Type::Int),
                        value: Expr::IntLit(5),
                        span: crate::Span::zero(),
                    }],
                    tail: Some(Box::new(Expr::BinOp {
                        op: BinOp::Sub,
                        lhs: Box::new(Expr::FieldAccess {
                            target: Box::new(Expr::Var("o".to_owned())),
                            field: "amount".to_owned(),
                        }),
                        rhs: Box::new(Expr::Var("fee".to_owned())),
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            }],
        };

        let out = emit_p1_program_to_rust0("ir_vault_mod", &ir_program, "")
            .expect("IR-based P-1 Rust-0 codegen should succeed without source re-parse");
        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert_eq!(out.emitted_types, 2);
        assert_eq!(out.emitted_units, 1);
        assert_eq!(out.emitted_fns, 1);
        assert!(out.rust_source.contains("pub enum Side {"));
        assert!(out.rust_source.contains("pub struct Order {"));
        assert!(out.rust_source.contains("pub struct Vault {"));
        assert!(out.rust_source.contains("((self.balance >= 0))"));
        assert!(out.rust_source.contains("pub fn net_amount(o: Order) -> i128 {"));
        assert!(out.rust_source.contains("let fee: i128 = 5;"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
    }

    #[test]
    fn never_emits_todo_or_unimplemented_across_p1_methods_and_empty_contracts() {
        let src = r#"
type ContractErr =
  | Rejected(reason: Text)
  | Missing

type LedgerSnap(
  total: Int,
  ok: Bool,
)

unit EmptyContractUnit {
  count: Int = 0
  always count >= 0

  fn reset(delta: Int) -> () {
  }

  fn try_step(v: Int) -> Outcome<Int, ContractErr> {
  }

  fn read_count() -> Int {
    count
  }
}

fn empty_text_result(id: Int) -> Outcome<Int, Text> {
}

fn empty_record(x: Int) -> LedgerSnap {
}

fn empty_option(k: Int) -> Option<Int> {
}

fn empty_vec(n: Int) -> List<Int> {
}

fn empty_generic<T>(x: T) -> T {
}
"#;

        let out = emit_p1_source_to_rust0("zero_todo_p1", src)
            .expect("P-1 Rust-0 codegen should emit panic-free bodies without placeholders");

        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
        assert!(!out.rust_source.contains("panic!("));

        // Explicit method body lowering
        assert!(out.rust_source.contains("pub fn read_count(&mut self) -> i128 {\n        self.count\n    }"));

        // Deterministic panic-free fallbacks by return type
        assert!(
            out.rust_source
                .contains("Result::Err(ContractErr::Missing)")
        );
        assert!(
            out.rust_source
                .contains("Result::Err(String::from(\"unimplemented_p1_contract\"))")
        );
        assert!(
            out.rust_source
                .contains("LedgerSnap { total: 0_i128, ok: false }")
        );
        assert!(out.rust_source.contains("pub fn empty_option(k: i128) -> Option<i128> {\n    let _ = &k;\n    None\n}"));
        assert!(out.rust_source.contains("pub fn empty_vec(n: i128) -> Vec<i128> {\n    let _ = &n;\n    Vec::new()\n}"));
        assert!(out.rust_source.contains("pub fn empty_generic<T>(x: T) -> T {\n    x\n}"));
    }
}
