//! @spec(SPEC-M4)
//! Function and design state-machine declaration lowering to Rust-0 backend specs.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::analysis::{
    block_uses_eff, is_var_assigned_in_block_scoped, is_var_used_in_block_scoped, validate_ident,
};
use super::expr_emit::emit_expr;
use super::stmt_emit::{emit_block_contents, emit_owned_return_expr};
use super::types::{is_type_copy_resolved, lower_type, will_backend_borrow_first};
use super::{EffectOpSig, FnCallSig, LowerCtx, LowerState};
use crate::rust0_master_backend::{BackendDesignSpec, BackendFnSpec};
use crate::{DesignDecl, DesignOnDecl, FnDecl, Program, Type};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

fn is_owned_string_ty(rust_ty: &str) -> bool {
    rust_ty == "String" || rust_ty == "std::string::String"
}

fn is_vec_ty(rust_ty: &str) -> bool {
    (rust_ty.starts_with("Vec<") || rust_ty.starts_with("std::vec::Vec<")) && rust_ty.ends_with('>')
}

/// Collects borrow-first call signatures for all top-level functions.
pub(super) fn collect_fn_call_sigs(program: &Program) -> Result<BTreeMap<String, FnCallSig>, String> {
    let mut sigs = BTreeMap::new();
    for func in &program.functions {
        let mut param_is_borrowed = Vec::with_capacity(func.params.len());
        let mut param_is_str_slice = Vec::with_capacity(func.params.len());
        let mut param_is_owned_string = Vec::with_capacity(func.params.len());

        for p in &func.params {
            let rust_ty = lower_type(&p.ty)?;
            let is_mutated = is_var_assigned_in_block_scoped(&p.name, &func.body);
            let is_string = is_owned_string_ty(&rust_ty);
            let borrowed = !is_mutated && will_backend_borrow_first(&rust_ty);
            let is_str = !is_mutated && is_string;
            let is_owned_str = is_mutated && is_string;
            param_is_borrowed.push(borrowed);
            param_is_str_slice.push(is_str);
            param_is_owned_string.push(is_owned_str);
        }

        sigs.insert(
            func.name.clone(),
            FnCallSig {
                param_is_borrowed,
                param_is_str_slice,
                param_is_owned_string,
                has_effects: !func.effects.is_empty(),
            },
        );
    }
    Ok(sigs)
}

/// Lowers a single `FnDecl` into a `BackendFnSpec`.
pub(super) fn lower_fn_decl(
    func: &FnDecl,
    enum_names: &BTreeSet<String>,
    copy_record_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<(BackendFnSpec, bool), String> {
    validate_ident(&func.name, "function")?;

    let mut params = Vec::with_capacity(func.params.len());
    let mut seen_params: BTreeSet<&str> = BTreeSet::new();
    let mut borrowed_params = BTreeSet::new();
    let mut borrowed_non_str_params = BTreeSet::new();
    let mut borrowed_copy_params = BTreeSet::new();
    let mut borrowed_str_params = BTreeSet::new();
    let mut borrowed_vec_params = BTreeSet::new();
    let mut state = LowerState::default();

    for p in &func.params {
        validate_ident(&p.name, "parameter")?;
        if !seen_params.insert(p.name.as_str()) {
            return Err(format!(
                "duplicate parameter `{}` in function `{}`",
                p.name, func.name
            ));
        }
        let rust_ty = lower_type(&p.ty)?;
        let is_mutated = is_var_assigned_in_block_scoped(&p.name, &func.body);
        let is_str_ty = is_owned_string_ty(&rust_ty);
        if is_mutated && is_str_ty {
            state.local_string_vars.insert(p.name.clone());
        }
        if !is_mutated && will_backend_borrow_first(&rust_ty) {
            borrowed_params.insert(p.name.clone());
            if is_str_ty {
                borrowed_str_params.insert(p.name.clone());
            } else {
                borrowed_non_str_params.insert(p.name.clone());
                if is_vec_ty(&rust_ty) {
                    borrowed_vec_params.insert(p.name.clone());
                } else if is_type_copy_resolved(&p.ty, copy_record_names, enum_names) {
                    borrowed_copy_params.insert(p.name.clone());
                }
            }
        }
        params.push((p.name.clone(), rust_ty, is_mutated));
    }

    let return_ty = lower_type(&func.ret_ty)?;
    let fn_returns_string = is_owned_string_ty(&return_ty);
    let has_eff = !func.effects.is_empty();

    let ctx = LowerCtx {
        fn_name: &func.name,
        enum_names,
        record_field_types,
        effect_ops,
        fn_sigs,
        borrowed_params,
        borrowed_non_str_params,
        borrowed_copy_params,
        borrowed_str_params,
        borrowed_vec_params,
        fn_returns_string,
        fn_effects: func.effects.clone(),
        has_eff,
        design_fields: BTreeSet::new(),
        design_param: None,
    };

    let mut body_out = String::new();

    // Suppress unused-variable/unused-mut/unused-assignment warnings on parameters
    // before any local shadowing can occur.
    if has_eff && !block_uses_eff(&func.body, &ctx) {
        let _ = writeln!(body_out, "let _ = &eff;");
    }
    for (p_name, _, is_mutated) in &params {
        if *is_mutated {
            let _ = writeln!(body_out, "let _ = &mut {p_name};");
        } else if !p_name.starts_with('_') && !is_var_used_in_block_scoped(p_name, &func.body) {
            let _ = writeln!(body_out, "let _ = &{p_name};");
        }
    }

    emit_block_contents(
        &func.body,
        0,
        false,
        fn_returns_string,
        &ctx,
        &mut state,
        &mut body_out,
    )?;

    Ok((
        BackendFnSpec {
            name: func.name.clone(),
            params,
            return_ty,
            effects: func.effects.clone(),
            is_pure: !has_eff,
            proof_erased_body: body_out.trim_end().to_owned(),
        },
        state.needs_decimal_rescale,
    ))
}

/// Lowers a single `DesignDecl` into a `BackendDesignSpec`.
pub(super) fn lower_design_decl(
    design: &DesignDecl,
    enum_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<(BackendDesignSpec, bool), String> {
    validate_ident(&design.name, "design")?;

    let mut fields = Vec::with_capacity(design.states.len());
    let mut design_fields = BTreeSet::new();
    let mut design_string_fields: BTreeSet<&str> = BTreeSet::new();
    for st in &design.states {
        validate_ident(&st.name, "design state field")?;
        if !design_fields.insert(st.name.clone()) {
            return Err(format!(
                "duplicate state field `{}` in design `{}`",
                st.name, design.name
            ));
        }
        let rust_ty = lower_type(&st.ty)?;
        if is_owned_string_ty(&rust_ty) {
            design_string_fields.insert(st.name.as_str());
        }
        fields.push((st.name.clone(), rust_ty));
    }

    let mut events = Vec::with_capacity(design.transitions.len());
    let mut seen_events: BTreeSet<&str> = BTreeSet::new();
    let mut needs_rescale = false;
    for tr in &design.transitions {
        if !seen_events.insert(tr.cmd_name.as_str()) {
            return Err(format!(
                "duplicate transition event `{}` in design `{}`",
                tr.cmd_name, design.name
            ));
        }
        let (ev, tr_rescale) = lower_design_transition(
            tr,
            &design_fields,
            &design_string_fields,
            enum_names,
            record_field_types,
            effect_ops,
            fn_sigs,
        )?;
        needs_rescale |= tr_rescale;
        events.push(ev);
    }

    Ok((
        BackendDesignSpec {
            name: design.name.clone(),
            fields,
            events,
        },
        needs_rescale,
    ))
}

/// Lowers a `DesignOnDecl` transition into `(event_name, param_ty, body)`.
fn lower_design_transition(
    tr: &DesignOnDecl,
    design_fields: &BTreeSet<String>,
    design_string_fields: &BTreeSet<&str>,
    enum_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<((String, String, String), bool), String> {
    validate_ident(&tr.cmd_name, "design event")?;

    let (param_ty, design_param) = if tr.param_name.is_empty() {
        ("()".to_owned(), None)
    } else {
        validate_ident(&tr.param_name, "design event parameter")?;
        (lower_type(&tr.param_ty)?, Some(tr.param_name.clone()))
    };

    let ctx = LowerCtx {
        fn_name: &tr.cmd_name,
        enum_names,
        record_field_types,
        effect_ops,
        fn_sigs,
        borrowed_params: BTreeSet::new(),
        borrowed_non_str_params: BTreeSet::new(),
        borrowed_copy_params: BTreeSet::new(),
        borrowed_str_params: BTreeSet::new(),
        borrowed_vec_params: BTreeSet::new(),
        fn_returns_string: false,
        fn_effects: BTreeSet::new(),
        has_eff: false,
        design_fields: design_fields.clone(),
        design_param,
    };
    let mut state = LowerState::default();

    let mut body = String::new();
    if let Some(guard_expr) = &tr.guard {
        body.push_str("if ");
        emit_expr(guard_expr, 0, &ctx, &mut state, &mut body)?;
        body.push_str(" {\n");
        for (target, val_expr) in &tr.updates {
            validate_ident(target, "design update target")?;
            let expect_string = design_string_fields.contains(target.as_str());
            body.push_str("    self.");
            body.push_str(target);
            body.push_str(" = ");
            emit_owned_return_expr(val_expr, 1, expect_string, &ctx, &mut state, &mut body)?;
            body.push_str(";\n");
        }
        body.push('}');
    } else {
        for (idx, (target, val_expr)) in tr.updates.iter().enumerate() {
            validate_ident(target, "design update target")?;
            let expect_string = design_string_fields.contains(target.as_str());
            if idx > 0 {
                body.push('\n');
            }
            body.push_str("self.");
            body.push_str(target);
            body.push_str(" = ");
            emit_owned_return_expr(val_expr, 0, expect_string, &ctx, &mut state, &mut body)?;
            body.push(';');
        }
    }

    Ok((
        (tr.cmd_name.clone(), param_ty, body),
        state.needs_decimal_rescale,
    ))
}
