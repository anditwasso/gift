// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Whole-Program Reachability & Rust-0 Dead-Code / Unused-Binding Hygiene Pass.
//!
//! When a multi-file `.gift` workspace (or single-file program) is lowered into a
//! standalone Rust 2024 crate and compiled with
//! `rustc --edition 2024 -C opt-level=3 -D warnings`, unreferenced private helper
//! functions, unreferenced records/enums, or unused local `let` bindings would
//! trigger `-D warnings` (`dead_code` or `unused_variables`) unless pruned or
//! sanitized. Emitted Rust-0 code must NEVER rely on `#[allow(...)]` or
//! `#![allow(...)]` suppression attributes.
//!
//! This pass provides:
//!
//!   [`prune_and_sanitize_program_for_binary`]: deterministic transitive-closure
//!   reachability pruning over `FnDecl`, `RecordDecl`, and `EnumDecl` rooted at
//!   explicit entry functions plus all `DesignDecl` state machines, followed by
//!   scope-aware `_`-prefixing of unused local `let` bindings.
//!
//!   [`audit_zero_warning_suppression`]: strict static audit verifying that emitted
//!   Rust 2024 source starts with `#![forbid(unsafe_code)]` and contains zero
//!   `#[allow(`, `#![allow(`, `todo!()`, or `unimplemented!()` constructs.
//!
//!   [`compile_hygienic_workspace_binary_rust0`]: end-to-end workspace compilation
//!   through Stages 0–5, reachability pruning & local-binding sanitization, Rust-0
//!   emission, and zero-warning-suppression auditing.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

const ERR_CGN_RUST0_EMIT: &str = "E-CGN-RUST0-EMIT";

use crate::spine_driver::{STAGE_6_RUST0, UnifiedDiagnostic};
use crate::spine_stage1_cst_hir::SourceFile;
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::spine_workspace_compiler::compile_workspace_spine;
use crate::{
    Block, DesignDecl, DesignSpecItem, EffectDecl, Expr, FnDecl, Program, RecordDecl, Stmt, Type,
};

/// Canonical diagnostic code emitted when Rust-0 hygiene auditing detects forbidden
/// warning suppressions, placeholder macros, or missing `#![forbid(unsafe_code)]`.
pub const ERR_CGN_HYGIENE_AUDIT: &str = "E-CGN-HYGIENE-AUDIT";

/// Deterministic summary report produced by the Whole-Program Reachability &
/// Rust-0 Hygiene Pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygienePassReport {
    pub reachable_functions: BTreeSet<String>,
    pub pruned_dead_functions: Vec<String>,
    pub reachable_records: BTreeSet<String>,
    pub pruned_dead_records: Vec<String>,
    pub reachable_enums: BTreeSet<String>,
    pub pruned_dead_enums: Vec<String>,
    pub unused_locals_prefixed: usize,
    pub zero_allow_attributes_verified: bool,
}

// ============================================================================
// Reachability Transitive Closure
// ============================================================================

struct ReachabilityState<'a> {
    fn_map: BTreeMap<&'a str, &'a FnDecl>,
    record_map: BTreeMap<&'a str, &'a RecordDecl>,
    enum_names: BTreeSet<&'a str>,

    reachable_functions: BTreeSet<String>,
    reachable_records: BTreeSet<String>,
    reachable_enums: BTreeSet<String>,

    fn_queue: VecDeque<String>,
    record_queue: VecDeque<String>,
}

impl<'a> ReachabilityState<'a> {
    fn new(program: &'a Program) -> Self {
        let fn_map: BTreeMap<&'a str, &'a FnDecl> = program
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f))
            .collect();
        let record_map: BTreeMap<&'a str, &'a RecordDecl> = program
            .records
            .iter()
            .map(|r| (r.name.as_str(), r))
            .collect();
        let enum_names: BTreeSet<&'a str> = program.enums.iter().map(|e| e.name.as_str()).collect();

        Self {
            fn_map,
            record_map,
            enum_names,
            reachable_functions: BTreeSet::new(),
            reachable_records: BTreeSet::new(),
            reachable_enums: BTreeSet::new(),
            fn_queue: VecDeque::new(),
            record_queue: VecDeque::new(),
        }
    }

    fn mark_fn(&mut self, name: &str) {
        if self.fn_map.contains_key(name) && self.reachable_functions.insert(name.to_owned()) {
            self.fn_queue.push_back(name.to_owned());
        }
    }

    fn mark_record(&mut self, name: &str) {
        if self.record_map.contains_key(name) && self.reachable_records.insert(name.to_owned()) {
            self.record_queue.push_back(name.to_owned());
        }
    }

    fn mark_enum(&mut self, name: &str) {
        if self.enum_names.contains(name) {
            self.reachable_enums.insert(name.to_owned());
        }
    }

    fn visit_type(&mut self, ty: &Type) {
        match ty {
            Type::Int | Type::Bool => {}
            Type::Named(name) => {
                self.mark_record(name);
                self.mark_enum(name);
            }
            Type::Generic { name, args } => {
                self.mark_record(name);
                self.mark_enum(name);
                for arg in args {
                    self.visit_type(arg);
                }
            }
            Type::Fn { params, ret } => {
                for param in params {
                    self.visit_type(param);
                }
                self.visit_type(ret);
            }
        }
    }

    fn visit_effect(&mut self, effect: &EffectDecl) {
        for op in &effect.ops {
            for param in &op.params {
                self.visit_type(&param.ty);
            }
            self.visit_type(&op.ret_ty);
        }
    }

    fn visit_design(&mut self, design: &DesignDecl) {
        for st in &design.states {
            self.visit_type(&st.ty);
        }
        for tr in &design.transitions {
            self.visit_type(&tr.param_ty);
            if let Some(guard) = &tr.guard {
                self.visit_expr(guard);
            }
            for (_, update_expr) in &tr.updates {
                self.visit_expr(update_expr);
            }
        }
        for spec in &design.specs {
            match spec {
                DesignSpecItem::Must(expr) => self.visit_expr(expr),
                DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _) => {}
            }
        }
    }

    fn visit_block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.visit_stmt(stmt);
        }
        if let Some(tail) = &block.tail {
            self.visit_expr(tail);
        }
    }

    fn visit_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { ty, value, .. } | Stmt::Var { ty, value, .. } => {
                if let Some(t) = ty {
                    self.visit_type(t);
                }
                self.visit_expr(value);
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                self.visit_expr(value);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                self.visit_expr(start);
                self.visit_expr(end);
                self.visit_block(body);
            }
            Stmt::Expr { expr, .. } => {
                self.visit_expr(expr);
            }
        }
    }

    fn visit_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::Var(_) => {}
            Expr::UnaryNeg(inner)
            | Expr::UnaryNot(inner)
            | Expr::FieldAccess { target: inner, .. } => {
                self.visit_expr(inner);
            }
            Expr::BinOp { lhs, rhs, .. } => {
                self.visit_expr(lhs);
                self.visit_expr(rhs);
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                self.visit_expr(cond);
                self.visit_expr(then_expr);
                self.visit_expr(else_expr);
            }
            Expr::Call { name, args } => {
                self.mark_fn(name);
                for arg in args {
                    self.visit_expr(arg);
                }
            }
            Expr::Perform { args, .. } => {
                for arg in args {
                    self.visit_expr(arg);
                }
            }
            Expr::RecordLit { type_name, fields } => {
                self.mark_record(type_name);
                for (_, fexpr) in fields {
                    self.visit_expr(fexpr);
                }
            }
            Expr::EnumVariant { enum_name, .. } => {
                self.mark_enum(enum_name);
            }
            Expr::Match { scrutinee, arms } => {
                self.visit_expr(scrutinee);
                for arm in arms {
                    self.mark_enum(&arm.enum_name);
                    self.visit_expr(&arm.body);
                }
            }
            Expr::Block(block) => {
                self.visit_block(block);
            }
        }
    }

    fn drain_closure(&mut self) {
        while !self.fn_queue.is_empty() || !self.record_queue.is_empty() {
            while let Some(fn_name) = self.fn_queue.pop_front() {
                if let Some(func) = self.fn_map.get(fn_name.as_str()).copied() {
                    for p in &func.params {
                        self.visit_type(&p.ty);
                    }
                    self.visit_type(&func.ret_ty);
                    self.visit_block(&func.body);
                }
            }

            while let Some(rec_name) = self.record_queue.pop_front() {
                if let Some(rec) = self.record_map.get(rec_name.as_str()).copied() {
                    for field in &rec.fields {
                        self.visit_type(&field.ty);
                    }
                }
            }
        }
    }
}

// ============================================================================
// Scope-Aware Unused Local `let` Sanitizer
// ============================================================================

/// Walks `block` recursively and prefixes any local `let` binding that is never
/// read in subsequent statements or the trailing expression with `_`.
fn sanitize_unused_lets_in_block(
    block: &mut Block,
    enum_names: &BTreeSet<String>,
    prefixed_count: &mut usize,
) {
    let stmt_count = block.stmts.len();
    for idx in 0..stmt_count {
        // First sanitize nested expressions/blocks inside this statement.
        match &mut block.stmts[idx] {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                sanitize_unused_lets_in_expr(value, enum_names, prefixed_count);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                sanitize_unused_lets_in_expr(start, enum_names, prefixed_count);
                sanitize_unused_lets_in_expr(end, enum_names, prefixed_count);
                sanitize_unused_lets_in_block(body, enum_names, prefixed_count);
            }
            Stmt::Expr { expr, .. } => {
                sanitize_unused_lets_in_expr(expr, enum_names, prefixed_count);
            }
        }

        // Then check if a `Stmt::Let` binding is ever read in subsequent statements or tail.
        let maybe_unused_name = match &block.stmts[idx] {
            Stmt::Let { name, .. } if !name.starts_with('_') => Some(name.clone()),
            _ => None,
        };

        if let Some(var_name) = maybe_unused_name {
            let rest_stmts = &block.stmts[idx + 1..];
            let is_read = is_var_read_in_slice_scoped(
                &var_name,
                rest_stmts,
                block.tail.as_deref(),
                enum_names,
            );
            if !is_read && let Stmt::Let { name, .. } = &mut block.stmts[idx] {
                *name = format!("_{var_name}");
                *prefixed_count += 1;
            }
        }
    }

    if let Some(tail) = &mut block.tail {
        sanitize_unused_lets_in_expr(tail, enum_names, prefixed_count);
    }
}

fn sanitize_unused_lets_in_expr(
    expr: &mut Expr,
    enum_names: &BTreeSet<String>,
    prefixed_count: &mut usize,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            sanitize_unused_lets_in_expr(inner, enum_names, prefixed_count);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            sanitize_unused_lets_in_expr(lhs, enum_names, prefixed_count);
            sanitize_unused_lets_in_expr(rhs, enum_names, prefixed_count);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            sanitize_unused_lets_in_expr(cond, enum_names, prefixed_count);
            sanitize_unused_lets_in_expr(then_expr, enum_names, prefixed_count);
            sanitize_unused_lets_in_expr(else_expr, enum_names, prefixed_count);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                sanitize_unused_lets_in_expr(arg, enum_names, prefixed_count);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                sanitize_unused_lets_in_expr(fexpr, enum_names, prefixed_count);
            }
        }
        Expr::Match { scrutinee, arms } => {
            sanitize_unused_lets_in_expr(scrutinee, enum_names, prefixed_count);
            for arm in arms {
                sanitize_unused_lets_in_expr(&mut arm.body, enum_names, prefixed_count);
            }
        }
        Expr::Block(block) => {
            sanitize_unused_lets_in_block(block, enum_names, prefixed_count);
        }
    }
}

/// Returns `true` if `var_name` (respecting local shadowing) is referenced within
/// `stmts` or `tail`.
fn is_var_read_in_slice_scoped(
    var_name: &str,
    stmts: &[Stmt],
    tail: Option<&Expr>,
    enum_names: &BTreeSet<String>,
) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if is_var_read_in_expr_scoped(var_name, value, enum_names) {
                    return true;
                }
                if name == var_name {
                    // Shadowed by a new binding of the same name; subsequent statements
                    // refer to the new binding, not the outer one.
                    return false;
                }
            }
            Stmt::Assign { name, value, .. } => {
                if name == var_name || is_var_read_in_expr_scoped(var_name, value, enum_names) {
                    return true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                if is_var_read_in_expr_scoped(var_name, start, enum_names)
                    || is_var_read_in_expr_scoped(var_name, end, enum_names)
                    || (var != var_name && is_var_read_in_block_scoped(var_name, body, enum_names))
                {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if is_var_read_in_expr_scoped(var_name, value, enum_names) {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if is_var_read_in_expr_scoped(var_name, expr, enum_names) {
                    return true;
                }
            }
        }
    }
    tail.is_some_and(|e| is_var_read_in_expr_scoped(var_name, e, enum_names))
}

fn is_var_read_in_block_scoped(
    var_name: &str,
    block: &Block,
    enum_names: &BTreeSet<String>,
) -> bool {
    is_var_read_in_slice_scoped(var_name, &block.stmts, block.tail.as_deref(), enum_names)
}

fn is_var_read_in_expr_scoped(var_name: &str, expr: &Expr, enum_names: &BTreeSet<String>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_) => false,
        Expr::Var(name) => name == var_name,
        Expr::EnumVariant { enum_name, .. } => {
            // Parser represents `ident.field` as `EnumVariant` when the receiver is
            // a bare identifier; treat it as a variable read if not a known enum type.
            !enum_names.contains(enum_name) && enum_name == var_name
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            is_var_read_in_expr_scoped(var_name, inner, enum_names)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            is_var_read_in_expr_scoped(var_name, lhs, enum_names)
                || is_var_read_in_expr_scoped(var_name, rhs, enum_names)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_var_read_in_expr_scoped(var_name, cond, enum_names)
                || is_var_read_in_expr_scoped(var_name, then_expr, enum_names)
                || is_var_read_in_expr_scoped(var_name, else_expr, enum_names)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => args
            .iter()
            .any(|a| is_var_read_in_expr_scoped(var_name, a, enum_names)),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| is_var_read_in_expr_scoped(var_name, fexpr, enum_names)),
        Expr::Match { scrutinee, arms } => {
            is_var_read_in_expr_scoped(var_name, scrutinee, enum_names)
                || arms
                    .iter()
                    .any(|arm| is_var_read_in_expr_scoped(var_name, &arm.body, enum_names))
        }
        Expr::Block(block) => is_var_read_in_block_scoped(var_name, block, enum_names),
    }
}

// ============================================================================
// Public Entry Points
// ============================================================================

/// Performs deterministic Whole-Program Reachability pruning and local `let`
/// unused-variable sanitization over `program`, rooted at `entry_roots` plus
/// every `DesignDecl` state machine (state fields, transitions, guards, and
/// spec invariants) and the signatures of all retained effect declarations.
pub fn prune_and_sanitize_program_for_binary(
    program: &Program,
    entry_roots: &[&str],
) -> (Program, HygienePassReport) {
    let mut state = ReachabilityState::new(program);

    for &root in entry_roots {
        state.mark_fn(root);
    }
    for design in &program.designs {
        state.visit_design(design);
    }
    for effect in &program.effects {
        state.visit_effect(effect);
    }
    state.drain_closure();

    let reachable_functions = state.reachable_functions;
    let reachable_records = state.reachable_records;
    let reachable_enums = state.reachable_enums;

    let mut kept_records = Vec::new();
    let mut pruned_dead_records = Vec::new();
    for rec in &program.records {
        if reachable_records.contains(&rec.name) {
            kept_records.push(rec.clone());
        } else {
            pruned_dead_records.push(rec.name.clone());
        }
    }

    let mut kept_enums = Vec::new();
    let mut pruned_dead_enums = Vec::new();
    for en in &program.enums {
        if reachable_enums.contains(&en.name) {
            kept_enums.push(en.clone());
        } else {
            pruned_dead_enums.push(en.name.clone());
        }
    }

    let mut kept_functions = Vec::new();
    let mut pruned_dead_functions = Vec::new();
    let mut unused_locals_prefixed = 0usize;
    for func in &program.functions {
        if reachable_functions.contains(&func.name) {
            let mut sanitized_fn = func.clone();
            sanitize_unused_lets_in_block(
                &mut sanitized_fn.body,
                &reachable_enums,
                &mut unused_locals_prefixed,
            );
            kept_functions.push(sanitized_fn);
        } else {
            pruned_dead_functions.push(func.name.clone());
        }
    }

    let pruned_program = Program {
        module: program.module.clone(),
        uses: program.uses.clone(),
        records: kept_records,
        enums: kept_enums,
        specs: program.specs.clone(),
        effects: program.effects.clone(),
        designs: program.designs.clone(),
        functions: kept_functions,
    };

    let report = HygienePassReport {
        reachable_functions,
        pruned_dead_functions,
        reachable_records,
        pruned_dead_records,
        reachable_enums,
        pruned_dead_enums,
        unused_locals_prefixed,
        zero_allow_attributes_verified: false,
    };

    (pruned_program, report)
}

/// Audits emitted Rust 2024 source to guarantee it:
///
///   starts with `#![forbid(unsafe_code)]`,
///
///   contains zero `#[allow(` or `#![allow(` warning-suppression attributes, and
///
///   contains zero `todo!()` or `unimplemented!()` placeholder macros.
pub fn audit_zero_warning_suppression(rust_source: &str) -> Result<(), Vec<String>> {
    let mut violations = Vec::new();

    if !rust_source
        .trim_start()
        .starts_with("#![forbid(unsafe_code)]")
    {
        violations
            .push("emitted Rust 2024 source must start with `#![forbid(unsafe_code)]`".to_string());
    }

    for (zero_idx, line) in rust_source.lines().enumerate() {
        let line_no = zero_idx + 1;
        let compact: String = line.chars().filter(|c| !c.is_ascii_whitespace()).collect();

        if compact.contains("#![allow(") {
            violations.push(format!(
                "line {line_no}: forbidden inner warning-suppression attribute `#![allow(...)]`"
            ));
        }
        if compact.contains("#[allow(") {
            violations.push(format!(
                "line {line_no}: forbidden warning-suppression attribute `#[allow(...)]`"
            ));
        }
        if compact.contains("todo!(") {
            violations.push(format!(
                "line {line_no}: forbidden placeholder macro `todo!(...)`"
            ));
        }
        if compact.contains("unimplemented!(") {
            violations.push(format!(
                "line {line_no}: forbidden placeholder macro `unimplemented!(...)`"
            ));
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Compiles a multi-file `.gift` workspace through Stages 0–5 via
/// [`compile_workspace_spine`], prunes unreachable functions/records/enums and
/// prefixes unused local `let` bindings via [`prune_and_sanitize_program_for_binary`],
/// emits Rust-0 via [`emit_program_rust0`], and verifies zero warning suppressions
/// via [`audit_zero_warning_suppression`].
pub fn compile_hygienic_workspace_binary_rust0(
    crate_name: &str,
    files: &[SourceFile],
    entry_fn: &str,
) -> Result<(SpineRustArtifact, HygienePassReport), Vec<UnifiedDiagnostic>> {
    let ws = compile_workspace_spine(crate_name, files)?;

    let (pruned_program, mut report) =
        prune_and_sanitize_program_for_binary(&ws.merged_program, &[entry_fn]);

    let root_file = files
        .first()
        .map(|f| f.path.clone())
        .unwrap_or_else(|| "<workspace>".to_string());

    let artifact = emit_program_rust0(crate_name, &pruned_program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: ERR_CGN_RUST0_EMIT.to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: root_file.clone(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!(
                "Stage 6A hygienic Rust-0 emission for crate `{crate_name}` rooted at `{entry_fn}`"
            )],
            witness: None,
            fix_hint:
                "Check reachable record/enum/function signatures for Rust 2024 compatibility."
                    .to_string(),
        }]
    })?;

    if let Err(violations) = audit_zero_warning_suppression(&artifact.lib_rs) {
        let diags = violations
            .into_iter()
            .map(|v| UnifiedDiagnostic {
                code: ERR_CGN_HYGIENE_AUDIT.to_string(),
                stage: STAGE_6_RUST0.to_string(),
                file: root_file.clone(),
                line: 1,
                col: 1,
                message: v.clone(),
                derivation: vec![format!(
                    "Zero-warning-suppression hygiene audit for crate `{crate_name}`"
                )],
                witness: Some(v),
                fix_hint: "Remove all `#[allow(...)]`, `#![allow(...)]`, `todo!()`, and `unimplemented!()` constructs and ensure `#![forbid(unsafe_code)]` is the crate header.".to_string(),
            })
            .collect();
        return Err(diags);
    }

    report.zero_allow_attributes_verified = true;
    Ok((artifact, report))
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn workspace_with_dead_code_and_unused_local() -> Vec<SourceFile> {
        vec![
            SourceFile {
                path: "src/app_bin.gift".to_string(),
                content: r#"
module app_bin;

use types_lib.Invoice;
use types_lib.Tier;
use math_lib.compute_fee;

pub fn main() -> Int {
    let scratch = 42;
    let inv = Invoice {
        amount: 100,
        tier: Tier.Pro,
    };
    compute_fee(inv)
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/math_lib.gift".to_string(),
                content: r#"
module math_lib;

use types_lib.Invoice;
use types_lib.Tier;

fn tier_rate(tier: Tier) -> Int {
    match tier {
        Tier.Basic => 2,
        Tier.Pro => 5,
    }
}

pub fn compute_fee(inv: Invoice) -> Int {
    let rate = tier_rate(inv.tier);
    inv.amount *? rate
}

fn unused_private_helper(x: Int) -> Int {
    x +? 1
}

pub fn unused_public_helper(x: Int) -> Int {
    unused_private_helper(x)
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/types_lib.gift".to_string(),
                content: r#"
module types_lib;

pub type Tier = Basic | Pro;

pub type LegacyStatus = Archived | Purged;

pub type Invoice = {
    amount: Int,
    tier: Tier,
};

pub type DeadAuditLog = {
    code: Int,
};
"#
                .to_string(),
            },
        ]
    }

    #[test]
    fn multi_module_workspace_prunes_dead_items_prefixes_unused_local_and_passes_audit() {
        let files = workspace_with_dead_code_and_unused_local();
        let (artifact, report) =
            compile_hygienic_workspace_binary_rust0("hygienic_ws_bin", &files, "main")
                .expect("hygienic workspace compilation must succeed");

        assert!(report.reachable_functions.contains("main"));
        assert!(report.reachable_functions.contains("compute_fee"));
        assert!(report.reachable_functions.contains("tier_rate"));
        assert!(!report.reachable_functions.contains("unused_private_helper"));
        assert!(!report.reachable_functions.contains("unused_public_helper"));
        assert_eq!(
            report.pruned_dead_functions,
            vec![
                "unused_private_helper".to_string(),
                "unused_public_helper".to_string(),
            ]
        );

        assert!(report.reachable_records.contains("Invoice"));
        assert!(!report.reachable_records.contains("DeadAuditLog"));
        assert_eq!(report.pruned_dead_records, vec!["DeadAuditLog".to_string()]);

        assert!(report.reachable_enums.contains("Tier"));
        assert!(!report.reachable_enums.contains("LegacyStatus"));
        assert_eq!(report.pruned_dead_enums, vec!["LegacyStatus".to_string()]);

        assert_eq!(report.unused_locals_prefixed, 1);
        assert!(report.zero_allow_attributes_verified);

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(
            artifact.lib_rs.contains("let _scratch = 42_i128;"),
            "expected `_scratch` prefix in emitted Rust-0:\n{}",
            artifact.lib_rs
        );
        assert!(!artifact.lib_rs.contains("DeadAuditLog"));
        assert!(!artifact.lib_rs.contains("LegacyStatus"));
        assert!(!artifact.lib_rs.contains("unused_private_helper"));
        assert!(!artifact.lib_rs.contains("unused_public_helper"));
        assert!(!artifact.lib_rs.contains("#[allow("));
        assert!(!artifact.lib_rs.contains("#![allow("));

        assert!(audit_zero_warning_suppression(&artifact.lib_rs).is_ok());
    }

    #[test]
    fn design_transitions_and_guards_retain_referenced_helpers_and_types() {
        let src = r#"
module vault_design;

type GuardMode = Strict | Relaxed;
type UnusedEnum = Alpha | Beta;

fn check_guard(x: Int) -> Bool {
    x >= 0
}

fn dead_helper(x: Int) -> Int {
    x +? 99
}

design Vault {
    state balance: Int = 100;
    state mode: GuardMode = 0;

    on Withdraw(amt: Int) when check_guard(amt) {
        balance = balance -? amt;
    }

    spec must balance >= 0;
}

pub fn main() -> Int {
    1
}
"#;
        let program = parse(src).expect("design program must parse");
        let (pruned, report) = prune_and_sanitize_program_for_binary(&program, &["main"]);

        assert!(report.reachable_functions.contains("main"));
        assert!(report.reachable_functions.contains("check_guard"));
        assert!(!report.reachable_functions.contains("dead_helper"));
        assert_eq!(
            report.pruned_dead_functions,
            vec!["dead_helper".to_string()]
        );

        assert!(report.reachable_enums.contains("GuardMode"));
        assert!(!report.reachable_enums.contains("UnusedEnum"));
        assert_eq!(report.pruned_dead_enums, vec!["UnusedEnum".to_string()]);
        assert_eq!(pruned.functions.len(), 2);
        assert_eq!(pruned.enums.len(), 1);
    }

    #[test]
    fn shadowed_and_nested_local_bindings_are_sanitized_with_scope_precision() {
        let src = r#"
module shadow_hygiene;

pub fn main() -> Int {
    let x = 10;
    let x = x +? 5;
    let dead_a = 1;
    let dead_a = 2;
    let _already_prefixed = 3;
    let res = if x > 10 {
        let inner_unused = 99;
        x +? 1
    } else {
        x
    };
    res
}
"#;
        let program = parse(src).expect("shadowing program must parse");
        let (pruned, report) = prune_and_sanitize_program_for_binary(&program, &["main"]);

        // `dead_a` (first), `dead_a` (second), and `inner_unused` must be prefixed.
        // Both `x` bindings are read (`x` by second `x`, second `x` by `if`),
        // `res` is returned, and `_already_prefixed` already starts with `_`.
        assert_eq!(report.unused_locals_prefixed, 3);

        let main_fn = &pruned.functions[0];
        let let_names: Vec<&str> = main_fn
            .body
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Let { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            let_names,
            vec!["x", "x", "_dead_a", "_dead_a", "_already_prefixed", "res"]
        );

        let artifact = emit_program_rust0("shadow_hygiene_crate", &pruned)
            .expect("sanitized program must emit Rust-0");
        assert!(artifact.lib_rs.contains("let _dead_a = 1_i128;"));
        assert!(artifact.lib_rs.contains("let _dead_a = 2_i128;"));
        assert!(artifact.lib_rs.contains("let _inner_unused = 99_i128;"));
        assert!(audit_zero_warning_suppression(&artifact.lib_rs).is_ok());
    }

    #[test]
    fn transitive_record_fields_and_nested_enums_stay_reachable() {
        let src = r#"
module transitive_types;

type InnerTag = Fast | Slow;
type DeadTag = Cold | Warm;

type InnerPayload = {
    tag: InnerTag,
    weight: Int,
};

type OuterEnvelope = {
    payload: InnerPayload,
};

type OrphanRecord = {
    dead: DeadTag,
};

pub fn main() -> Int {
    let p = InnerPayload { tag: InnerTag.Fast, weight: 7 };
    let env = OuterEnvelope { payload: p };
    env.payload.weight
}
"#;
        let program = parse(src).expect("transitive types program must parse");
        let (pruned, report) = prune_and_sanitize_program_for_binary(&program, &["main"]);

        assert!(report.reachable_records.contains("OuterEnvelope"));
        assert!(report.reachable_records.contains("InnerPayload"));
        assert!(!report.reachable_records.contains("OrphanRecord"));
        assert_eq!(report.pruned_dead_records, vec!["OrphanRecord".to_string()]);

        assert!(report.reachable_enums.contains("InnerTag"));
        assert!(!report.reachable_enums.contains("DeadTag"));
        assert_eq!(report.pruned_dead_enums, vec!["DeadTag".to_string()]);
        assert_eq!(report.unused_locals_prefixed, 0);
        assert_eq!(pruned.records.len(), 2);
        assert_eq!(pruned.enums.len(), 1);
    }

    #[test]
    fn retained_effect_signatures_keep_transitive_types_without_runtime_calls() {
        let src = r#"
type PayloadKind = First | Second;
type Receipt = Recorded | Rejected;
type Payload = { kind: PayloadKind };
type UnusedRecord = { value: Int };

effect Sink {
    fn put(payload: Payload) -> Receipt;
}

fn main() -> Int { 1 }
"#;
        let program = parse(src).expect("effect signature program must parse");
        let (pruned, report) = prune_and_sanitize_program_for_binary(&program, &["main"]);

        assert_eq!(pruned.effects, program.effects);
        assert_eq!(
            report.reachable_records,
            BTreeSet::from(["Payload".to_owned()])
        );
        assert_eq!(
            report.reachable_enums,
            BTreeSet::from(["PayloadKind".to_owned(), "Receipt".to_owned()])
        );
        assert_eq!(report.pruned_dead_records, vec!["UnusedRecord".to_owned()]);
    }

    #[test]
    fn audit_zero_warning_suppression_rejects_allow_attributes_todo_and_missing_forbid() {
        let dirty_source = r#"
#![allow(unused)]

#[allow(dead_code)]
pub fn helper() -> i128 {
    todo!()
}

pub fn other() -> i128 {
    unimplemented!()
}
"#;
        let errs = audit_zero_warning_suppression(dirty_source)
            .expect_err("dirty Rust source must fail zero-warning-suppression audit");

        assert!(
            errs.iter().any(|e| e.contains("#![forbid(unsafe_code)]")),
            "expected missing #![forbid(unsafe_code)] violation, got: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.contains("#![allow(")),
            "expected #![allow(...)] violation, got: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.contains("#[allow(")),
            "expected #[allow(...)] violation, got: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.contains("todo!")),
            "expected todo!() violation, got: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.contains("unimplemented!")),
            "expected unimplemented!() violation, got: {errs:?}"
        );
    }

    #[test]
    fn audit_zero_warning_suppression_accepts_clean_rust2024_source() {
        let clean_source = r#"#![forbid(unsafe_code)]

pub fn main() -> i128 {
    let _scratch = 42_i128;
    100_i128
}
"#;
        assert_eq!(audit_zero_warning_suppression(clean_source), Ok(()));
    }
}
