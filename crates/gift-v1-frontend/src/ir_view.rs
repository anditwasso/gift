// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)

//! Minimal read-only IR view facade for `gift-v1-frontend`.
//!
//! Provides a stable, owned, read-only projection over [`crate::ir_core::Program`]
//! without exposing internal compiler pass types, mutable state, or orphan-rule
//! wrappers. This module serves as the Wave 39 decoupling contract for any future
//! physical crate extraction (`gift-diagrams`, `gift-fuzzers`, `gift-interop`)
//! while preserving the validated 11-crate workspace topology.

use crate::ir_core::{
    DesignDecl, EffectDecl, EffectOp, EnumDecl, FnDecl, Param, Program, RecordDecl, RecordField,
    Span, SpecConservesDecl, Type,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Immutable source span projected from canonical IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SpanView {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

impl SpanView {
    #[must_use]
    pub const fn from_span(span: Span) -> Self {
        Self {
            start: span.start,
            end: span.end,
            line: span.line,
            col: span.col,
        }
    }
}

/// Read-only owned representation of a canonical Gift type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TypeView {
    gift_repr: String,
    rust_repr: String,
}

impl TypeView {
    #[must_use]
    pub fn from_type(ty: &Type) -> Self {
        Self {
            gift_repr: ty.to_gift_string(),
            rust_repr: ty.to_rust_string(),
        }
    }

    #[must_use]
    pub fn gift_repr(&self) -> &str {
        self.gift_repr.as_str()
    }

    #[must_use]
    pub fn rust_repr(&self) -> &str {
        self.rust_repr.as_str()
    }
}

/// Read-only view of a function or effect-operation parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamView {
    name: String,
    ty: TypeView,
    span: SpanView,
}

impl ParamView {
    #[must_use]
    pub fn from_param(param: &Param) -> Self {
        Self {
            name: param.name.clone(),
            ty: TypeView::from_type(&param.ty),
            span: SpanView::from_span(param.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn ty(&self) -> &TypeView {
        &self.ty
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of a record field declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordFieldView {
    name: String,
    ty: TypeView,
    span: SpanView,
}

impl RecordFieldView {
    #[must_use]
    pub fn from_field(field: &RecordField) -> Self {
        Self {
            name: field.name.clone(),
            ty: TypeView::from_type(&field.ty),
            span: SpanView::from_span(field.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn ty(&self) -> &TypeView {
        &self.ty
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of a top-level record or nominal-unit declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordView {
    name: String,
    fields: Vec<RecordFieldView>,
    is_unit: bool,
    span: SpanView,
}

impl RecordView {
    #[must_use]
    pub fn from_record(record: &RecordDecl) -> Self {
        Self {
            name: record.name.clone(),
            fields: record
                .fields
                .iter()
                .map(RecordFieldView::from_field)
                .collect(),
            is_unit: record.is_unit,
            span: SpanView::from_span(record.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn fields(&self) -> &[RecordFieldView] {
        self.fields.as_slice()
    }

    #[must_use]
    pub const fn is_unit(&self) -> bool {
        self.is_unit
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of a top-level enum declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumView {
    name: String,
    variants: Vec<String>,
    span: SpanView,
}

impl EnumView {
    #[must_use]
    pub fn from_enum(decl: &EnumDecl) -> Self {
        Self {
            name: decl.name.clone(),
            variants: decl.variants.clone(),
            span: SpanView::from_span(decl.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn variants(&self) -> &[String] {
        self.variants.as_slice()
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of an operation inside an `effect` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectOpView {
    name: String,
    params: Vec<ParamView>,
    ret_ty: TypeView,
    span: SpanView,
}

impl EffectOpView {
    #[must_use]
    pub fn from_op(op: &EffectOp) -> Self {
        Self {
            name: op.name.clone(),
            params: op.params.iter().map(ParamView::from_param).collect(),
            ret_ty: TypeView::from_type(&op.ret_ty),
            span: SpanView::from_span(op.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn params(&self) -> &[ParamView] {
        self.params.as_slice()
    }

    #[must_use]
    pub fn ret_ty(&self) -> &TypeView {
        &self.ret_ty
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of a top-level `effect` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectView {
    name: String,
    ops: Vec<EffectOpView>,
    span: SpanView,
}

impl EffectView {
    #[must_use]
    pub fn from_effect(decl: &EffectDecl) -> Self {
        Self {
            name: decl.name.clone(),
            ops: decl.ops.iter().map(EffectOpView::from_op).collect(),
            span: SpanView::from_span(decl.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn ops(&self) -> &[EffectOpView] {
        self.ops.as_slice()
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of a top-level `spec conserves` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecConservesView {
    name: String,
    params: Vec<ParamView>,
    span: SpanView,
}

impl SpecConservesView {
    #[must_use]
    pub fn from_spec(spec: &SpecConservesDecl) -> Self {
        Self {
            name: spec.name.clone(),
            params: spec.params.iter().map(ParamView::from_param).collect(),
            span: SpanView::from_span(spec.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn params(&self) -> &[ParamView] {
        self.params.as_slice()
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only summary view of a `design` state-machine declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignView {
    name: String,
    state_count: usize,
    transition_count: usize,
    spec_count: usize,
    span: SpanView,
}

impl DesignView {
    #[must_use]
    pub fn from_design(design: &DesignDecl) -> Self {
        Self {
            name: design.name.clone(),
            state_count: design.states.len(),
            transition_count: design.transitions.len(),
            spec_count: design.specs.len(),
            span: SpanView::from_span(design.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub const fn state_count(&self) -> usize {
        self.state_count
    }

    #[must_use]
    pub const fn transition_count(&self) -> usize {
        self.transition_count
    }

    #[must_use]
    pub const fn spec_count(&self) -> usize {
        self.spec_count
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Read-only view of a top-level function signature and structural body metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionView {
    name: String,
    type_params: Vec<String>,
    params: Vec<ParamView>,
    ret_ty: TypeView,
    effects: BTreeSet<String>,
    stmt_count: usize,
    has_tail_expr: bool,
    span: SpanView,
}

impl FunctionView {
    #[must_use]
    pub fn from_fn(func: &FnDecl) -> Self {
        Self {
            name: func.name.clone(),
            type_params: func.type_params.clone(),
            params: func.params.iter().map(ParamView::from_param).collect(),
            ret_ty: TypeView::from_type(&func.ret_ty),
            effects: func.effects.clone(),
            stmt_count: func.body.stmts.len(),
            has_tail_expr: func.body.tail.is_some(),
            span: SpanView::from_span(func.span),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn type_params(&self) -> &[String] {
        self.type_params.as_slice()
    }

    #[must_use]
    pub fn params(&self) -> &[ParamView] {
        self.params.as_slice()
    }

    #[must_use]
    pub fn ret_ty(&self) -> &TypeView {
        &self.ret_ty
    }

    #[must_use]
    pub fn effects(&self) -> &BTreeSet<String> {
        &self.effects
    }

    #[must_use]
    pub fn is_pure(&self) -> bool {
        self.effects.is_empty()
    }

    #[must_use]
    pub const fn stmt_count(&self) -> usize {
        self.stmt_count
    }

    #[must_use]
    pub const fn has_tail_expr(&self) -> bool {
        self.has_tail_expr
    }

    #[must_use]
    pub const fn span(&self) -> SpanView {
        self.span
    }
}

/// Stable, owned, read-only view of a canonical [`Program`].
///
/// Downstream projection tools (such as diagram projectors, fuzzers, or interop
/// exporters) consume `ProgramView` without depending on internal frontend passes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramView {
    module_path: Option<Vec<String>>,
    uses: Vec<Vec<String>>,
    records: Vec<RecordView>,
    enums: Vec<EnumView>,
    specs: Vec<SpecConservesView>,
    effects: Vec<EffectView>,
    designs: Vec<DesignView>,
    functions: Vec<FunctionView>,
}

impl ProgramView {
    /// Projects a canonical [`Program`] into an owned read-only [`ProgramView`].
    #[must_use]
    pub fn from_program(program: &Program) -> Self {
        Self {
            module_path: program.module.as_ref().map(|m| m.path.clone()),
            uses: program.uses.iter().map(|u| u.path.clone()).collect(),
            records: program
                .records
                .iter()
                .map(RecordView::from_record)
                .collect(),
            enums: program.enums.iter().map(EnumView::from_enum).collect(),
            specs: program
                .specs
                .iter()
                .map(SpecConservesView::from_spec)
                .collect(),
            effects: program
                .effects
                .iter()
                .map(EffectView::from_effect)
                .collect(),
            designs: program
                .designs
                .iter()
                .map(DesignView::from_design)
                .collect(),
            functions: program.functions.iter().map(FunctionView::from_fn).collect(),
        }
    }

    #[must_use]
    pub fn module_path(&self) -> Option<&[String]> {
        self.module_path.as_deref()
    }

    #[must_use]
    pub fn uses(&self) -> &[Vec<String>] {
        self.uses.as_slice()
    }

    #[must_use]
    pub fn records(&self) -> &[RecordView] {
        self.records.as_slice()
    }

    #[must_use]
    pub fn enums(&self) -> &[EnumView] {
        self.enums.as_slice()
    }

    #[must_use]
    pub fn specs(&self) -> &[SpecConservesView] {
        self.specs.as_slice()
    }

    #[must_use]
    pub fn effects(&self) -> &[EffectView] {
        self.effects.as_slice()
    }

    #[must_use]
    pub fn designs(&self) -> &[DesignView] {
        self.designs.as_slice()
    }

    #[must_use]
    pub fn functions(&self) -> &[FunctionView] {
        self.functions.as_slice()
    }

    #[must_use]
    pub fn find_function(&self, name: &str) -> Option<&FunctionView> {
        self.functions.iter().find(|f| f.name == name)
    }

    #[must_use]
    pub fn find_record(&self, name: &str) -> Option<&RecordView> {
        self.records.iter().find(|r| r.name == name)
    }

    #[must_use]
    pub fn find_enum(&self, name: &str) -> Option<&EnumView> {
        self.enums.iter().find(|e| e.name == name)
    }

    /// Returns the deterministic sorted union of all effect names declared in
    /// top-level `effect` items or referenced in function signatures.
    #[must_use]
    pub fn all_declared_effects(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for eff in &self.effects {
            out.insert(eff.name.clone());
        }
        for func in &self.functions {
            for eff in &func.effects {
                out.insert(eff.clone());
            }
        }
        out
    }
}

impl From<&Program> for ProgramView {
    fn from(program: &Program) -> Self {
        Self::from_program(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_canonical_program_as_read_only_view() {
        let src = r#"
module demo.ledger;
type Entry = { amount: Int };
fn add(a: Int, b: Int) -> Int {
    a + b
}
"#;
        let program = match crate::parse(src) {
            Ok(p) => p,
            Err(err) => panic!("expected canonical program to parse: {err}"),
        };
        let view = ProgramView::from_program(&program);
        assert_eq!(
            view.module_path(),
            Some(&["demo".to_string(), "ledger".to_string()][..])
        );
        assert_eq!(view.records().len(), 1);
        assert_eq!(view.functions().len(), 1);
        let add_fn = view.find_function("add");
        assert!(add_fn.is_some());
        if let Some(f) = add_fn {
            assert!(f.is_pure());
            assert_eq!(f.params().len(), 2);
            assert_eq!(f.ret_ty().gift_repr(), "Int");
            assert_eq!(f.ret_ty().rust_repr(), "i128");
        }
    }
}
