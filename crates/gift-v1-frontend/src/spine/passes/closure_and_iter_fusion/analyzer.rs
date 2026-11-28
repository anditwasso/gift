// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{Block, DesignDecl, Expr, FnDecl, Stmt, Type};

use super::ast_utils::{count_block_var_uses, render_expr};
use super::closure_scanner::{
    VarUsage, detect_direct_clone_source, extract_explicit_closure, scan_closure_body,
    unwrap_dyn_fn_box,
};
use super::pipeline_helpers::{
    build_stage_from_args, check_pipeline_fusion_gate, classify_call_stage, extract_pipe_rhs_stage,
    is_candidate_pipeline, render_fused_loop_plan,
};
use super::type_context::{ProgramTypeContext, ScopeEnv, VarInfo, is_dyn_fn_type};
use super::{
    CaptureMode, CapturedVarDetail, ClosureCapturePlan, ClosureDispatchKind, ClosureTraitKind,
    EffectPurityLattice, FusedIterPipeline, FusedIterStage, IterStageKind, IterTerminalKind,
    LoopBoundSpec, P1ClosureIterFusionReport, RejectedIterPipeline,
};

// ============================================================================
// Raw Pipeline Representation (Internal)
// ============================================================================

#[derive(Debug, Clone)]
pub(super) struct RawPipeline {
    pub(super) source_expr: String,
    pub(super) source_ast: Option<Expr>,
    pub(super) stages: Vec<FusedIterStage>,
    pub(super) callback_exprs: Vec<CallbackSite>,
    pub(super) has_pipe_syntax: bool,
}

#[derive(Debug, Clone)]
pub(super) struct CallbackSite {
    pub(super) stage_kind: IterStageKind,
    pub(super) expr: Expr,
}

// ============================================================================
// Core Analyzer Engine
// ============================================================================

pub(super) struct FusionAndCaptureAnalyzer {
    ctx: ProgramTypeContext,
    fn_purity: BTreeMap<String, EffectPurityLattice>,
    pipelines: Vec<FusedIterPipeline>,
    rejected_pipelines: Vec<RejectedIterPipeline>,
    closures: Vec<ClosureCapturePlan>,
    extra_eliminated_dyn_boxes: usize,
    extra_eliminated_clones: usize,
}

impl FusionAndCaptureAnalyzer {
    pub(super) fn new(
        ctx: ProgramTypeContext,
        fn_purity: BTreeMap<String, EffectPurityLattice>,
    ) -> Self {
        Self {
            ctx,
            fn_purity,
            pipelines: Vec::new(),
            rejected_pipelines: Vec::new(),
            closures: Vec::new(),
            extra_eliminated_dyn_boxes: 0,
            extra_eliminated_clones: 0,
        }
    }

    pub(super) fn analyze_function(&mut self, func: &FnDecl) {
        let mut env = ScopeEnv::default();
        env.push_frame();

        for param in &func.params {
            if is_dyn_fn_type(&param.ty) {
                self.extra_eliminated_dyn_boxes += 1;
            }
            let is_copy = self.ctx.is_copy_type(&param.ty);
            env.insert(
                param.name.clone(),
                VarInfo {
                    ty: Some(param.ty.clone()),
                    is_copy,
                    is_local: false,
                    cloned_from: None,
                },
            );
        }

        self.analyze_block(&func.name, &func.body, &mut env, true);
        env.pop_frame();
    }

    pub(super) fn analyze_design(&mut self, design: &DesignDecl) {
        let mut env = ScopeEnv::default();
        env.push_frame();

        for state in &design.states {
            let is_copy = self.ctx.is_copy_type(&state.ty);
            env.insert(
                state.name.clone(),
                VarInfo {
                    ty: Some(state.ty.clone()),
                    is_copy,
                    is_local: false,
                    cloned_from: None,
                },
            );
        }

        for trans in &design.transitions {
            let fn_label = format!("{}::on_{}", design.name, trans.cmd_name);
            env.push_frame();
            let param_copy = self.ctx.is_copy_type(&trans.param_ty);
            env.insert(
                trans.param_name.clone(),
                VarInfo {
                    ty: Some(trans.param_ty.clone()),
                    is_copy: param_copy,
                    is_local: false,
                    cloned_from: None,
                },
            );

            let empty_lets = BTreeMap::new();
            if let Some(guard) = &trans.guard {
                self.analyze_expr(&fn_label, guard, &env, false, &mut empty_lets.clone());
            }
            for (_, rhs) in &trans.updates {
                self.analyze_expr(&fn_label, rhs, &env, false, &mut empty_lets.clone());
            }
            env.pop_frame();
        }

        env.pop_frame();
    }

    fn analyze_block(
        &mut self,
        fn_name: &str,
        block: &Block,
        env: &mut ScopeEnv,
        tail_escapes: bool,
    ) {
        env.push_frame();

        // Pre-count local variable references in this block so single-use `let`
        // pipeline stages can be deforested across statements without double counting.
        let use_counts = count_block_var_uses(block);
        let mut single_use_pipe_lets: BTreeMap<String, RawPipeline> = BTreeMap::new();

        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name, ty, value, ..
                } => {
                    if let Some(declared_ty) = ty
                        && is_dyn_fn_type(declared_ty)
                    {
                        self.extra_eliminated_dyn_boxes += 1;
                    }

                    let uses = use_counts.get(name).copied().unwrap_or(0);
                    let mut deferred_pipe = false;
                    if uses == 1
                        && let Some(raw) =
                            self.try_extract_pipeline(value, &mut single_use_pipe_lets)
                    {
                        if check_pipeline_fusion_gate(
                            &raw,
                            &self.fn_purity,
                            EffectPurityLattice::Pure,
                        )
                        .is_ok()
                        {
                            single_use_pipe_lets.insert(name.clone(), raw);
                            deferred_pipe = true;
                        } else if is_candidate_pipeline(&raw) {
                            self.finalize_raw_pipeline(fn_name, raw, env);
                            deferred_pipe = true;
                        }
                    }

                    if !deferred_pipe {
                        self.analyze_expr(fn_name, value, env, false, &mut single_use_pipe_lets);
                    }

                    let inferred_ty = ty.clone().or_else(|| self.ctx.infer_expr_type(value, env));
                    let is_copy = inferred_ty
                        .as_ref()
                        .is_some_and(|t| self.ctx.is_copy_type(t));
                    let cloned_from = detect_direct_clone_source(value);
                    env.insert(
                        name.clone(),
                        VarInfo {
                            ty: inferred_ty,
                            is_copy,
                            is_local: true,
                            cloned_from,
                        },
                    );
                }
                Stmt::Var {
                    name, ty, value, ..
                } => {
                    if let Some(declared_ty) = ty
                        && is_dyn_fn_type(declared_ty)
                    {
                        self.extra_eliminated_dyn_boxes += 1;
                    }
                    self.analyze_expr(fn_name, value, env, false, &mut single_use_pipe_lets);
                    let inferred_ty = ty.clone().or_else(|| self.ctx.infer_expr_type(value, env));
                    let is_copy = inferred_ty
                        .as_ref()
                        .is_some_and(|t| self.ctx.is_copy_type(t));
                    env.insert(
                        name.clone(),
                        VarInfo {
                            ty: inferred_ty,
                            is_copy,
                            is_local: true,
                            cloned_from: detect_direct_clone_source(value),
                        },
                    );
                }
                Stmt::Assign { value, .. } => {
                    self.analyze_expr(fn_name, value, env, false, &mut single_use_pipe_lets);
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    self.analyze_expr(fn_name, start, env, false, &mut single_use_pipe_lets);
                    self.analyze_expr(fn_name, end, env, false, &mut single_use_pipe_lets);
                    env.push_frame();
                    env.insert(
                        var.clone(),
                        VarInfo {
                            ty: Some(Type::Int),
                            is_copy: true,
                            is_local: true,
                            cloned_from: None,
                        },
                    );
                    self.analyze_block(fn_name, body, env, false);
                    env.pop_frame();
                }
                Stmt::Return { value, .. } => {
                    self.analyze_expr(fn_name, value, env, true, &mut single_use_pipe_lets);
                }
                Stmt::Expr { expr, .. } => {
                    self.analyze_expr(fn_name, expr, env, false, &mut single_use_pipe_lets);
                }
            }
        }

        if let Some(tail) = &block.tail {
            self.analyze_expr(fn_name, tail, env, tail_escapes, &mut single_use_pipe_lets);
        }

        // Flush any unconsumed deferred pipelines (e.g. returned directly via variable).
        let remaining: Vec<(String, RawPipeline)> = single_use_pipe_lets.into_iter().collect();
        for (_, raw) in remaining {
            self.finalize_raw_pipeline(fn_name, raw, env);
        }

        env.pop_frame();
    }

    fn analyze_expr(
        &mut self,
        fn_name: &str,
        expr: &Expr,
        env: &ScopeEnv,
        escapes: bool,
        single_use_pipe_lets: &mut BTreeMap<String, RawPipeline>,
    ) {
        // 1. Check for boxed dynamic closure wrapper (`Box::new(closure(...))`, `box_dyn_fn(...)`).
        if let Some(inner) = unwrap_dyn_fn_box(expr) {
            if let Some((params, body)) = extract_explicit_closure(inner) {
                self.record_closure(fn_name, params, body, env, escapes, 1);
                return;
            }
            // Even if wrapping a non-explicit closure expression, devirtualize the box.
            self.extra_eliminated_dyn_boxes += 1;
            self.analyze_expr(fn_name, inner, env, escapes, single_use_pipe_lets);
            return;
        }

        // 2. Check for explicit closure expression (`closure(x, body)`, `lambda(x, y, body)`).
        if let Some((params, body)) = extract_explicit_closure(expr) {
            self.record_closure(fn_name, params, body, env, escapes, 0);
            return;
        }

        // 3. Check for fusible iterator pipeline or `|>` pipe chain.
        if let Some(raw) = self.try_extract_pipeline(expr, single_use_pipe_lets) {
            if is_candidate_pipeline(&raw) {
                self.finalize_raw_pipeline(fn_name, raw, env);
                return;
            }
            // Single standalone stage (e.g. a lone `filter(xs, pred)`): still analyze
            // its source and callback closures without recording a multi-stage fusion.
            if let Some(src) = &raw.source_ast {
                self.analyze_expr(fn_name, src, env, false, single_use_pipe_lets);
            }
            for cb in &raw.callback_exprs {
                self.analyze_hof_callback(fn_name, cb.stage_kind, &cb.expr, env);
            }
            return;
        }

        // 4. Recurse into subexpressions.
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::Var(_)
            | Expr::EnumVariant { .. } => {}
            Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
                self.analyze_expr(fn_name, inner, env, false, single_use_pipe_lets);
            }
            Expr::BinOp { lhs, rhs, .. } => {
                self.analyze_expr(fn_name, lhs, env, false, single_use_pipe_lets);
                self.analyze_expr(fn_name, rhs, env, false, single_use_pipe_lets);
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                self.analyze_expr(fn_name, cond, env, false, single_use_pipe_lets);
                self.analyze_expr(fn_name, then_expr, env, escapes, single_use_pipe_lets);
                self.analyze_expr(fn_name, else_expr, env, escapes, single_use_pipe_lets);
            }
            Expr::Call { args, .. } | Expr::Perform { args, .. } => {
                for arg in args {
                    self.analyze_expr(fn_name, arg, env, false, single_use_pipe_lets);
                }
            }
            Expr::RecordLit { fields, .. } => {
                for (_, val) in fields {
                    self.analyze_expr(fn_name, val, env, escapes, single_use_pipe_lets);
                }
            }
            Expr::FieldAccess { target, .. } => {
                self.analyze_expr(fn_name, target, env, false, single_use_pipe_lets);
            }
            Expr::Match { scrutinee, arms } => {
                self.analyze_expr(fn_name, scrutinee, env, false, single_use_pipe_lets);
                for arm in arms {
                    self.analyze_expr(fn_name, &arm.body, env, escapes, single_use_pipe_lets);
                }
            }
            Expr::Block(blk) => {
                let mut cloned_env = env.clone();
                self.analyze_block(fn_name, blk, &mut cloned_env, escapes);
            }
        }
    }

    fn finalize_raw_pipeline(&mut self, fn_name: &str, raw: RawPipeline, env: &ScopeEnv) {
        if !is_candidate_pipeline(&raw) {
            for cb in &raw.callback_exprs {
                self.analyze_hof_callback(fn_name, cb.stage_kind, &cb.expr, env);
            }
            return;
        }

        // Analyze any nested expressions inside the base source (if not a trivial var).
        if let Some(src) = &raw.source_ast {
            let mut empty_lets = BTreeMap::new();
            self.analyze_expr(fn_name, src, env, false, &mut empty_lets);
        }

        // Analyze every callback closure inside the stages and track newly added closures
        // to detect mutable captures (`ByMutRef` / `FnMut`).
        let closures_before = self.closures.len();
        for cb in &raw.callback_exprs {
            self.analyze_hof_callback(fn_name, cb.stage_kind, &cb.expr, env);
        }

        // Compute joined capture purity across all callback closures in this pipeline.
        let mut capture_purity = EffectPurityLattice::Pure;
        for cl in &self.closures[closures_before..] {
            if cl.trait_kind == ClosureTraitKind::FnMut {
                capture_purity = capture_purity.join(EffectPurityLattice::LocalMut);
            }
            for mode in cl.captures.values() {
                capture_purity = capture_purity.join(EffectPurityLattice::from_capture_mode(*mode));
            }
        }

        // Enforce D5/D6 `GATED_MECHANIZE` gate via EffectPurityLattice: allow fusion ONLY
        // when `joined_purity <= EffectPurityLattice::ReadOnly` and no short-circuiting stage exists.
        let joined_purity = match check_pipeline_fusion_gate(&raw, &self.fn_purity, capture_purity)
        {
            Ok(purity) => purity,
            Err(reason) => {
                self.rejected_pipelines.push(RejectedIterPipeline {
                    function_name: fn_name.to_string(),
                    source_expr: raw.source_expr,
                    reason,
                });
                return;
            }
        };

        let terminal = raw
            .stages
            .last()
            .map_or(IterTerminalKind::LazyStream, |s| s.kind.to_terminal_kind());
        let zero_heap_alloc = terminal != IterTerminalKind::Collect;

        // Every stage-to-stage boundary in a fused pipeline eliminates an intermediate Vec.
        let eliminated_intermediate_vecs = raw.stages.len().saturating_sub(1);

        // Compute tightest static loop bound (minimum of any `Take(k)` caps).
        let mut min_cap: Option<i128> = None;
        for st in &raw.stages {
            if let Some(cap) = st.static_take_cap {
                let non_neg = cap.max(0);
                min_cap = Some(match min_cap {
                    Some(prev) => prev.min(non_neg),
                    None => non_neg,
                });
            }
        }
        let bound = match min_cap {
            Some(cap) => LoopBoundSpec::StaticCap(cap),
            None => LoopBoundSpec::SourceLength(raw.source_expr.clone()),
        };

        let fused_loop_plan_rust = render_fused_loop_plan(&raw.source_expr, &raw.stages, terminal);
        let pipeline_id = format!("{}::pipe_{}", fn_name, self.pipelines.len());

        self.pipelines.push(FusedIterPipeline {
            pipeline_id,
            function_name: fn_name.to_string(),
            source_expr: raw.source_expr,
            stages: raw.stages,
            terminal,
            bound,
            eliminated_intermediate_vecs,
            zero_heap_alloc,
            effect_purity: joined_purity,
            fused_loop_plan_rust,
        });
    }

    fn try_extract_pipeline(
        &self,
        expr: &Expr,
        single_use_pipe_lets: &mut BTreeMap<String, RawPipeline>,
    ) -> Option<RawPipeline> {
        let Expr::Call { name, args } = expr else {
            return None;
        };

        // Case A: Explicit `|>` / `pipe(lhs, rhs)` operator.
        if (name == "|>" || name == "pipe") && args.len() == 2 {
            let lhs = &args[0];
            let rhs = &args[1];
            let mut base = self
                .extract_upstream_or_source(lhs, single_use_pipe_lets)
                .unwrap_or_else(|| RawPipeline {
                    source_expr: render_expr(lhs),
                    source_ast: Some(lhs.clone()),
                    stages: Vec::new(),
                    callback_exprs: Vec::new(),
                    has_pipe_syntax: true,
                });
            base.has_pipe_syntax = true;
            if let Some((stage, cb)) = extract_pipe_rhs_stage(rhs) {
                base.stages.push(stage);
                if let Some(site) = cb {
                    base.callback_exprs.push(site);
                }
                return Some(base);
            }
            return None;
        }

        // Case B: Iterator stage call (`filter`, `map`, `take`, `fold`, `iter.map`, `xs.filter`, etc.).
        let (stage_kind, implicit_receiver) = classify_call_stage(name, args.len())?;

        let (receiver_opt, stage_args): (Option<&Expr>, &[Expr]) =
            if let Some(recv_name) = implicit_receiver {
                let _ = recv_name;
                (None, args.as_slice())
            } else if !args.is_empty() {
                (Some(&args[0]), &args[1..])
            } else {
                return None;
            };

        let mut base = if let Some(recv_expr) = receiver_opt {
            self.extract_upstream_or_source(recv_expr, single_use_pipe_lets)
                .unwrap_or_else(|| RawPipeline {
                    source_expr: render_expr(recv_expr),
                    source_ast: Some(recv_expr.clone()),
                    stages: Vec::new(),
                    callback_exprs: Vec::new(),
                    has_pipe_syntax: false,
                })
        } else {
            let recv_name = implicit_receiver.unwrap_or("source");
            if let Some(deferred) = single_use_pipe_lets.remove(recv_name) {
                deferred
            } else {
                RawPipeline {
                    source_expr: recv_name.to_string(),
                    source_ast: None,
                    stages: Vec::new(),
                    callback_exprs: Vec::new(),
                    has_pipe_syntax: false,
                }
            }
        };

        let (stage, cb) = build_stage_from_args(stage_kind, name, stage_args, false);
        base.stages.push(stage);
        if let Some(site) = cb {
            base.callback_exprs.push(site);
        }
        Some(base)
    }

    fn extract_upstream_or_source(
        &self,
        expr: &Expr,
        single_use_pipe_lets: &mut BTreeMap<String, RawPipeline>,
    ) -> Option<RawPipeline> {
        if let Expr::Var(var_name) = expr {
            if let Some(deferred) = single_use_pipe_lets.remove(var_name) {
                return Some(deferred);
            }
            return None;
        }
        self.try_extract_pipeline(expr, single_use_pipe_lets)
    }

    fn analyze_hof_callback(
        &mut self,
        fn_name: &str,
        stage_kind: IterStageKind,
        cb_expr: &Expr,
        env: &ScopeEnv,
    ) {
        // Unwrap optional `Box::new` / `box_dyn_fn` around the HOF callback.
        let (inner_expr, dyn_boxes) = match unwrap_dyn_fn_box(cb_expr) {
            Some(inner) => (inner, 1usize),
            None => (cb_expr, 0usize),
        };

        // Explicit closure `closure(x, body)` / `lambda(x, body)`.
        if let Some((params, body)) = extract_explicit_closure(inner_expr) {
            self.record_closure(fn_name, params, body, env, false, dyn_boxes);
            return;
        }

        // Bare top-level function pointer (e.g., `map(xs, double)`): zero captures.
        if let Expr::Var(v) = inner_expr
            && self.ctx.is_global_symbol(v)
            && env.lookup(v).is_none()
        {
            if dyn_boxes > 0 {
                self.extra_eliminated_dyn_boxes += dyn_boxes;
            }
            return;
        }

        // Inline expression or block callback (e.g. `filter(xs, x > threshold)`).
        let default_params = match stage_kind {
            IterStageKind::Fold => vec!["__acc".to_string(), "__item".to_string()],
            _ => vec!["__item".to_string()],
        };
        self.record_closure(fn_name, default_params, inner_expr, env, false, dyn_boxes);
    }

    fn record_closure(
        &mut self,
        fn_name: &str,
        params: Vec<String>,
        body: &Expr,
        env: &ScopeEnv,
        escapes: bool,
        eliminated_dyn_fn_boxes: usize,
    ) {
        let mut local_bound = BTreeSet::new();
        for p in &params {
            local_bound.insert(p.clone());
        }

        let mut usage_map: BTreeMap<String, VarUsage> = BTreeMap::new();
        scan_closure_body(body, &self.ctx, env, &mut local_bound, &mut usage_map, true);

        let mut captures = BTreeMap::new();
        let mut capture_details = Vec::new();
        let mut total_eliminated_clones = 0usize;

        for (var_name, usage) in usage_map {
            let Some(info) = env.lookup(&var_name) else {
                continue;
            };
            let inferred_type = info
                .ty
                .as_ref()
                .map_or_else(|| "Unknown".to_string(), Type::to_gift_string);

            // Minimal-privilege classification:
            // 1. Mutated -> ByMutRef (or ByMove if escaping a stack local)
            // 2. Consumed non-Copy -> ByMove
            // 3. Escaping non-Copy local -> ByMove
            // 4. Copy -> ByCopy
            // 5. Read-only non-Copy -> BySharedRef
            let mode = if usage.is_mutated {
                if escapes && info.is_local {
                    CaptureMode::ByMove
                } else {
                    CaptureMode::ByMutRef
                }
            } else if (usage.is_consumed && !info.is_copy)
                || (escapes && !info.is_copy && info.is_local)
            {
                CaptureMode::ByMove
            } else if info.is_copy {
                CaptureMode::ByCopy
            } else {
                CaptureMode::BySharedRef
            };

            // Count redundant `.clone()` calls eliminated by `ByCopy` / `BySharedRef`.
            let mut clones_eliminated = if info.is_copy || !usage.is_consumed {
                usage.clone_calls
            } else {
                0
            };

            // If this captured binding was created via `let x_copy = clone(orig);`
            // solely for a read-only non-escaping capture, eliminate that pre-closure clone too.
            if !escapes
                && info.cloned_from.is_some()
                && matches!(mode, CaptureMode::ByCopy | CaptureMode::BySharedRef)
            {
                clones_eliminated += 1;
                self.extra_eliminated_clones += 1;
            }

            total_eliminated_clones += clones_eliminated;
            captures.insert(var_name.clone(), mode);
            capture_details.push(CapturedVarDetail {
                name: var_name,
                inferred_type,
                is_copy: info.is_copy,
                is_read: usage.is_read,
                is_mutated: usage.is_mutated,
                is_consumed: usage.is_consumed,
                mode,
                redundant_clones_eliminated: clones_eliminated,
            });
        }

        let trait_kind = ClosureTraitKind::from_captures(&captures);
        let dispatch_kind = if captures.is_empty() {
            ClosureDispatchKind::ZeroSizedFnItem
        } else {
            ClosureDispatchKind::StaticMonomorphized
        };

        let rust_signature_hint = format!(
            "impl {}({}) /* dispatch: {:?}, captures: {} */",
            trait_kind.rust_trait_name(),
            params.join(", "),
            dispatch_kind,
            captures.len()
        );

        let closure_id = format!("{}::closure_{}", fn_name, self.closures.len());
        self.closures.push(ClosureCapturePlan {
            closure_id,
            function_name: fn_name.to_string(),
            params,
            captures,
            capture_details,
            trait_kind,
            dispatch_kind,
            escapes_defining_scope: escapes,
            eliminated_clones: total_eliminated_clones,
            eliminated_dyn_fn_boxes,
            rust_signature_hint,
        });
    }

    pub(super) fn into_report(self) -> P1ClosureIterFusionReport {
        let fused_iter_pipelines = self.pipelines.len();
        let mut eliminated_intermediate_vecs = 0usize;
        for pipe in &self.pipelines {
            eliminated_intermediate_vecs += pipe.eliminated_intermediate_vecs;
        }

        let analyzed_closures = self.closures.len();
        let mut capture_mode_counts: BTreeMap<CaptureMode, usize> = BTreeMap::new();
        let mut closure_trait_counts: BTreeMap<ClosureTraitKind, usize> = BTreeMap::new();
        let mut eliminated_clones = 0usize;
        let mut eliminated_dyn_fn_boxes = self.extra_eliminated_dyn_boxes;

        for cl in &self.closures {
            *closure_trait_counts.entry(cl.trait_kind).or_insert(0) += 1;
            for mode in cl.captures.values() {
                *capture_mode_counts.entry(*mode).or_insert(0) += 1;
            }
            eliminated_clones += cl.eliminated_clones;
            eliminated_dyn_fn_boxes += cl.eliminated_dyn_fn_boxes;
        }

        // `extra_eliminated_clones` is already folded into each closure's `eliminated_clones`.
        let _ = self.extra_eliminated_clones;

        let zero_alloc_and_zero_dyn_dispatch = self.pipelines.iter().all(|p| p.zero_heap_alloc)
            && self.closures.iter().all(|c| {
                matches!(
                    c.dispatch_kind,
                    ClosureDispatchKind::ZeroSizedFnItem | ClosureDispatchKind::StaticMonomorphized
                )
            });

        P1ClosureIterFusionReport {
            fused_iter_pipelines,
            eliminated_intermediate_vecs,
            pipelines: self.pipelines,
            rejected_pipelines: self.rejected_pipelines,
            analyzed_closures,
            closures: self.closures,
            capture_mode_counts,
            closure_trait_counts,
            eliminated_clones,
            eliminated_dyn_fn_boxes,
            zero_alloc_and_zero_dyn_dispatch,
        }
    }
}
