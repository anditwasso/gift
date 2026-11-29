// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Expr, Program, Type};

use super::SMALL_COPY_CAPTURE_MAX_BYTES;
use super::pipeline_helpers::last_segment;

// ============================================================================
// Internal Type & Copy-Semantics Context
// ============================================================================

pub(super) struct ProgramTypeContext {
    fn_names: BTreeSet<String>,
    fn_ret_types: BTreeMap<String, Type>,
    enum_names: BTreeSet<String>,
    record_fields: BTreeMap<String, Vec<(String, Type)>>,
    effect_names: BTreeSet<String>,
}

impl ProgramTypeContext {
    pub(super) fn from_program(program: &Program) -> Self {
        let mut fn_names = BTreeSet::new();
        let mut fn_ret_types = BTreeMap::new();
        for f in &program.functions {
            fn_names.insert(f.name.clone());
            fn_ret_types.insert(f.name.clone(), f.ret_ty.clone());
        }

        let mut enum_names = BTreeSet::new();
        for e in &program.enums {
            enum_names.insert(e.name.clone());
        }

        let mut record_fields = BTreeMap::new();
        for r in &program.records {
            let fields = r
                .fields
                .iter()
                .map(|field| (field.name.clone(), field.ty.clone()))
                .collect();
            record_fields.insert(r.name.clone(), fields);
        }

        let mut effect_names = BTreeSet::new();
        for eff in &program.effects {
            effect_names.insert(eff.name.clone());
        }

        Self {
            fn_names,
            fn_ret_types,
            enum_names,
            record_fields,
            effect_names,
        }
    }

    pub(super) fn is_global_symbol(&self, name: &str) -> bool {
        self.fn_names.contains(name)
            || self.enum_names.contains(name)
            || self.effect_names.contains(name)
            || self.record_fields.contains_key(name)
            || is_builtin_symbol(name)
    }

    pub(super) fn is_copy_type(&self, ty: &Type) -> bool {
        let mut visited = BTreeSet::new();
        self.is_copy_type_inner(ty, &mut visited)
            && self.estimate_type_size(ty, &mut BTreeSet::new()) <= SMALL_COPY_CAPTURE_MAX_BYTES
    }

    fn is_copy_type_inner(&self, ty: &Type, visited: &mut BTreeSet<String>) -> bool {
        match ty {
            Type::Int | Type::Bool | Type::Fn { .. } => true,
            Type::Named(name) => {
                if is_copy_scalar_name(name) || self.enum_names.contains(name) {
                    return true;
                }
                if is_heap_type_name(name) {
                    return false;
                }
                if let Some(fields) = self.record_fields.get(name) {
                    if !visited.insert(name.clone()) {
                        return false;
                    }
                    let all_copy = fields
                        .iter()
                        .all(|(_, fty)| self.is_copy_type_inner(fty, visited));
                    visited.remove(name);
                    return all_copy;
                }
                false
            }
            Type::Generic { name, args } => match name.as_str() {
                "Option" | "Result" => args.iter().all(|arg| self.is_copy_type_inner(arg, visited)),
                _ => false,
            },
        }
    }

    pub(super) fn estimate_type_size(&self, ty: &Type, visited: &mut BTreeSet<String>) -> usize {
        match ty {
            Type::Bool => 1,
            Type::Int | Type::Fn { .. } => 8,
            Type::Named(name) => match name.as_str() {
                "Bool" | "U8" | "I8" | "Unit" | "()" => 1,
                "U16" | "I16" => 2,
                "U32" | "I32" => 4,
                "U64" | "I64" | "Int" | "Decimal" | "Duration" => 8,
                "U128" | "I128" => 16,
                "String" | "Vec" | "BTreeMap" | "BTreeSet" | "Bytes" | "Buffer" => 24,
                other => {
                    if self.enum_names.contains(other) {
                        1
                    } else if let Some(fields) = self.record_fields.get(other) {
                        if !visited.insert(other.to_string()) {
                            return 32;
                        }
                        let mut total = 0usize;
                        for (_, fty) in fields {
                            total = total.saturating_add(self.estimate_type_size(fty, visited));
                        }
                        visited.remove(other);
                        total
                    } else {
                        24
                    }
                }
            },
            Type::Generic { name, args } => match name.as_str() {
                "Option" => args.first().map_or(8, |inner| {
                    self.estimate_type_size(inner, visited).saturating_add(8)
                }),
                "Result" => {
                    let mut max_arg = 0usize;
                    for a in args {
                        let sz = self.estimate_type_size(a, visited);
                        if sz > max_arg {
                            max_arg = sz;
                        }
                    }
                    max_arg.saturating_add(8)
                }
                _ => 24,
            },
        }
    }

    pub(super) fn infer_expr_type(&self, expr: &Expr, env: &ScopeEnv) -> Option<Type> {
        match expr {
            Expr::IntLit(_) => Some(Type::Int),
            Expr::DecimalLit { .. } => Some(Type::Named("Decimal".to_string())),
            Expr::DurationLit { .. } => Some(Type::Named("Duration".to_string())),
            Expr::BoolLit(_) => Some(Type::Bool),
            Expr::StrLit(_) => Some(Type::Named("String".to_string())),
            Expr::Var(name) => env.lookup(name).and_then(|v| v.ty.clone()),
            Expr::UnaryNeg(_) => Some(Type::Int),
            Expr::UnaryNot(_) => Some(Type::Bool),
            Expr::BinOp { op, .. } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => Some(Type::Bool),
                BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul => Some(Type::Int),
            },
            Expr::If { then_expr, .. } => self.infer_expr_type(then_expr, env),
            Expr::Call { name, args } => {
                if let Some(ret) = self.fn_ret_types.get(name) {
                    return Some(ret.clone());
                }
                let lower = last_segment(name);
                match lower {
                    "vec_new" | "new_vec" | "collect" | "to_vec" => Some(Type::Generic {
                        name: "Vec".to_string(),
                        args: vec![Type::Int],
                    }),
                    "map_new" | "btree_map_new" => Some(Type::Generic {
                        name: "BTreeMap".to_string(),
                        args: vec![Type::Int, Type::Int],
                    }),
                    "clone" => args.first().and_then(|a| self.infer_expr_type(a, env)),
                    "len" | "count" | "sum" => Some(Type::Int),
                    "any" | "all" | "is_empty" | "contains" => Some(Type::Bool),
                    _ => None,
                }
            }
            Expr::Perform { .. } => None,
            Expr::RecordLit { type_name, .. } => Some(Type::Named(type_name.clone())),
            Expr::FieldAccess { target, field } => {
                if let Some(Type::Named(rec_name)) = self.infer_expr_type(target, env)
                    && let Some(fields) = self.record_fields.get(&rec_name)
                {
                    for (fname, fty) in fields {
                        if fname == field {
                            return Some(fty.clone());
                        }
                    }
                }
                None
            }
            Expr::EnumVariant { enum_name, .. } => Some(Type::Named(enum_name.clone())),
            Expr::Match { arms, .. } => arms
                .first()
                .and_then(|arm| self.infer_expr_type(&arm.body, env)),
            Expr::Block(blk) => blk
                .tail
                .as_deref()
                .and_then(|t| self.infer_expr_type(t, env)),
        }
    }
}

fn is_copy_scalar_name(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "Bool"
            | "U8"
            | "U16"
            | "U32"
            | "U64"
            | "U128"
            | "I8"
            | "I16"
            | "I32"
            | "I64"
            | "I128"
            | "Decimal"
            | "Duration"
            | "Unit"
            | "()"
    )
}

fn is_heap_type_name(name: &str) -> bool {
    matches!(
        name,
        "String" | "Vec" | "BTreeMap" | "BTreeSet" | "Bytes" | "Buffer" | "DynFn"
    ) || name.starts_with("Box<")
        || name.contains("dyn Fn")
}

pub(super) fn is_dyn_fn_type(ty: &Type) -> bool {
    match ty {
        Type::Named(n) => n.contains("dyn Fn") || n == "DynFn" || n.starts_with("Box<dyn"),
        Type::Generic { name, args } => {
            if name == "Box" {
                args.iter().any(is_dyn_fn_type)
            } else {
                name.contains("DynFn")
            }
        }
        Type::Int | Type::Bool | Type::Fn { .. } => false,
    }
}

fn is_builtin_symbol(name: &str) -> bool {
    matches!(
        name,
        "filter"
            | "filter_map"
            | "map"
            | "flat_map"
            | "take"
            | "take_while"
            | "limit"
            | "skip"
            | "skip_while"
            | "fold"
            | "reduce"
            | "sum"
            | "count"
            | "any"
            | "all"
            | "for_each"
            | "collect"
            | "to_vec"
            | "pipe"
            | "|>"
            | "closure"
            | "lambda"
            | "fn"
            | "clone"
            | "drop"
            | "consume"
            | "move"
            | "len"
            | "get"
            | "push"
            | "insert"
            | "remove"
            | "pop"
            | "clear"
            | "set"
            | "is_empty"
            | "contains"
            | "into_iter"
            | "Box::new"
            | "box_dyn_fn"
            | "dyn_fn"
            | "to_dyn_fn"
            | "boxed_closure"
            | "box_closure"
            | "true"
            | "false"
    )
}

// ============================================================================
// Lexical Scope Environment
// ============================================================================

#[derive(Debug, Clone)]
pub(super) struct VarInfo {
    pub(super) ty: Option<Type>,
    pub(super) is_copy: bool,
    pub(super) is_local: bool,
    pub(super) cloned_from: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct ScopeEnv {
    frames: Vec<BTreeMap<String, VarInfo>>,
}

impl ScopeEnv {
    pub(super) fn push_frame(&mut self) {
        self.frames.push(BTreeMap::new());
    }

    pub(super) fn pop_frame(&mut self) {
        self.frames.pop();
    }

    pub(super) fn insert(&mut self, name: String, info: VarInfo) {
        if let Some(frame) = self.frames.last_mut() {
            frame.insert(name, info);
        }
    }

    pub(super) fn lookup(&self, name: &str) -> Option<&VarInfo> {
        for frame in self.frames.iter().rev() {
            if let Some(info) = frame.get(name) {
                return Some(info);
            }
        }
        None
    }
}
