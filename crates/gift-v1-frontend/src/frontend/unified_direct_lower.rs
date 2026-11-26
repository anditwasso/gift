#![forbid(unsafe_code)]
// @spec(SPEC-M2)
// @spec(SPEC-M3)
// @spec(SPEC-M4)

//! **DEPRECATED / 遗留前端退役公告（ADR-072 / ADR-073）**：
//! 本模块属于遗留前端实现，已被基于 **P-1 22 关键字零重载规范** 的规范前端
//! `frontend::p1_canonical`（及 `v27_unified_*` 管线）替代；保留全部既有 `pub`
//! 符号仅用于源码级向后兼容与平滑迁移。新代码请统一迁移至 `frontend::p1_canonical`。
//!
//! Gift 统一单遍直降引擎（Unified Direct CST -> Program AST Lowerer · M2–M4）。
//!
//! 严格遵循单主干架构与第一性原理：
//! - **零 `canonical_core_source` 字符串拼接，零再次文本重解析**：直接从词法与无损 CST 产出
//!   [`crate::Program`] AST 并无缝接入 Stages 3–6（THIR / MIR / Wall 2 `GFC1` / Rust-0 / `gift-vm`）；
//! - **强制执行 FE-01**：具名实体/记录构造统一使用圆括号 `Vault(buyer: 100, seller: 0)`，
//!   遇到旧式 C/Rust 花括号构造 `Vault { buyer: 100 }` 硬报错 `E-SYN-CTOR-REQUIRES-PARENS`；
//! - **强制执行 FE-02**：经 [`crate::unified_lexer::lex_unified`] 执行无分号三条确定性续行律与禁混写；
//! - **强制执行 FE-03**：实体内部零字段遮蔽（`E-SCOPE-FIELD-SHADOW`）、外部参数与纯规则 100% 引用透明；
//! - **强制执行 FE-04**：私有规则 100% 零标注双向/Rank-1 推导，`port` 与导出 `pub` 实体规则强制显式签名
//!   （`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）并禁绝多态递归（`E-TYP-POLY-RECURSION`）；
//! - **强制执行 FE-05**：N 元（`n >= 3`）Karr 仿射 × 模板多面体守恒位宽推演、端口越界拦截
//!   （`E-RANGE-PORT-OVERFLOW`）、`schema.lock` 拓宽预警（`W-OWN-LAYOUT-WIDENED`）与 `QF_NIA` 诚实守卫。

use std::collections::{BTreeMap, BTreeSet};

use crate::omega_bitwidth_synth::{EntityLayoutReport, ValueInterval, synthesize_entity_layout, synthesize_optimal_int};
use crate::omega_lexer::OmegaKeyword;
use crate::spine_driver::{
    STAGE_1_2, SpineBuildOutput, SpineCheckReport, UnifiedDiagnostic, spine_build_program,
    spine_check_program, spine_run_program,
};
use crate::spine_stage6_vm::SpineVmRun;
#[allow(deprecated)]
use crate::unified_cst::{parse_unified_cst, reconstruct_cst_source};
#[allow(deprecated)]
use crate::unified_lexer::{
    UnifiedDocComment, UnifiedLexError, UnifiedTokKind, UnifiedToken, lex_unified,
};
use crate::{
    BinOp, Block, DesignDecl, DesignOnDecl, DesignSpecItem, DesignStateDecl, EffectDecl, EffectOp,
    EnumDecl, Expr, FnDecl, MatchArm, Param, Program, RecordDecl, RecordField, Span, Stmt, Type,
};

/// Canonical P-1 frontend module superseding this legacy frontend (`ADR-072`/`ADR-073`).
pub const LEGACY_FRONTEND_SUPERSEDED_BY: &str = "frontend::p1_canonical";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedDecideHole {
    pub line: usize,
    pub col: usize,
    pub enclosing_symbol: String,
    pub reason: String,
}

/// 为 FE-07 LSP `textDocument/inlayHint` 提供内联透视锚点与计算结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedInlayAnnotation {
    pub line: usize,
    pub col: usize,
    pub label: String,
    pub tooltip: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectLowerReport {
    pub program: Program,
    pub diagnostics: Vec<UnifiedDiagnostic>,
    pub decide_holes: Vec<UnifiedDecideHole>,
    pub field_intervals: BTreeMap<String, ValueInterval>,
    pub entity_layouts: BTreeMap<String, EntityLayoutReport>,
    pub inlay_annotations: Vec<UnifiedInlayAnnotation>,
    pub doc_comments: BTreeMap<String, Vec<String>>,
    pub trivia_comments: Vec<UnifiedDocComment>,
    pub entities_lowered: usize,
    pub rules_lowered: usize,
    pub ports_lowered: usize,
    pub binds_lowered: usize,
    pub units_declared: Vec<String>,
    pub chained_comparisons_lowered: usize,
    pub placeholder_lambdas_lowered: usize,
}

fn lex_err_to_diag(file: &str, src: &str, err: UnifiedLexError) -> UnifiedDiagnostic {
    let witness = src
        .lines()
        .nth(err.line.saturating_sub(1))
        .map(|s| format!("line {}: {}", err.line, s.trim()));
    UnifiedDiagnostic {
        code: err.code.clone(),
        stage: STAGE_1_2.to_string(),
        file: file.to_string(),
        line: err.line.max(1),
        col: err.col.max(1),
        message: err.message,
        derivation: vec![format!("M1 lexical/physical preflight rejected token at {}:{}", err.line, err.col)],
        witness,
        fix_hint: err.fix_hint,
    }
}

/// 将统一 Gift 源码经单遍词法与无损 CST 直接降级为 Core `Program`（零字符串二次序列化）。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn lower_unified_source_to_program(
    file: &str,
    src: &str,
) -> Result<DirectLowerReport, Vec<UnifiedDiagnostic>> {
    // 1. 先执行无损 CST（覆盖畸形恢复审计与 /// 文档注释提取）
    let cst = parse_unified_cst(src);
    debug_assert_eq!(reconstruct_cst_source(&cst.root), src);

    // 2. 执行严格 M1 词法及 FE-02 三条确定性续行律
    let lex_stream = lex_unified(src).map_err(|e| vec![lex_err_to_diag(file, src, e)])?;

    let mut ctx = DirectLowerer {
        file: file.to_string(),
        src: src.to_string(),
        tokens: lex_stream.tokens,
        pos: 0,
        diags: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
        bound_ops: BTreeSet::new(),
        port_ops_arg_bounds: BTreeMap::new(),
        unit_names: BTreeSet::new(),
        expr_units: Vec::new(),
        enum_variants: BTreeMap::new(),
        record_fields: BTreeMap::new(),
        decide_holes: Vec::new(),
        field_intervals: BTreeMap::new(),
        entity_layouts: BTreeMap::new(),
        inlay_annotations: Vec::new(),
        entities_lowered: 0,
        rules_lowered: 0,
        ports_lowered: 0,
        binds_lowered: 0,
        units_declared: Vec::new(),
        chained_comparisons_lowered: 0,
        placeholder_lambdas_lowered: 0,
        temp_counter: 0,
        fn_signatures: BTreeMap::new(),
    };

    ctx.parse_program()?;
    ctx.infer_and_propagate_signatures()?;

    if !ctx.diags.iter().all(|d| d.code.starts_with("W-")) {
        let errs: Vec<UnifiedDiagnostic> = ctx
            .diags
            .into_iter()
            .filter(|d| !d.code.starts_with("W-"))
            .collect();
        return Err(errs);
    }

    let program = Program {
        module: None,
        uses: Vec::new(),
        records: ctx.records,
        enums: ctx.enums,
        specs: ctx.specs,
        effects: ctx.effects,
        designs: ctx.designs,
        functions: ctx.functions,
    };

    Ok(DirectLowerReport {
        program,
        diagnostics: ctx.diags,
        decide_holes: ctx.decide_holes,
        field_intervals: ctx.field_intervals,
        entity_layouts: ctx.entity_layouts,
        inlay_annotations: ctx.inlay_annotations,
        doc_comments: cst.doc_comments,
        trivia_comments: lex_stream.trivia_comments,
        entities_lowered: ctx.entities_lowered,
        rules_lowered: ctx.rules_lowered,
        ports_lowered: ctx.ports_lowered,
        binds_lowered: ctx.binds_lowered,
        units_declared: ctx.units_declared,
        chained_comparisons_lowered: ctx.chained_comparisons_lowered,
        placeholder_lambdas_lowered: ctx.placeholder_lambdas_lowered,
    })
}

/// 统一 Gift 直降 + 全链路 Spine 检查（Stages 3–5 + Wall 2）。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn check_unified_gift(
    file: &str,
    src: &str,
) -> Result<(DirectLowerReport, SpineCheckReport), Vec<UnifiedDiagnostic>> {
    let lower = lower_unified_source_to_program(file, src)?;
    let report = spine_check_program(file, &lower.program)?;
    Ok((lower, report))
}

/// 统一 Gift 直降 + 全链路 Spine 构建（Stages 3–6A `#![forbid(unsafe_code)]` Rust 2024）。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn build_unified_gift(
    crate_name: &str,
    file: &str,
    src: &str,
) -> Result<(DirectLowerReport, SpineBuildOutput), Vec<UnifiedDiagnostic>> {
    let lower = lower_unified_source_to_program(file, src)?;
    let built = spine_build_program(crate_name, file, &lower.program)?;
    Ok((lower, built))
}

/// 统一 Gift 直降 + 全链路 Spine 构建与 `gift-vm` 执行（Stages 3–6B）。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn compile_and_run_unified_gift(
    file: &str,
    src: &str,
    entry_fn: &str,
) -> Result<(DirectLowerReport, SpineBuildOutput, SpineVmRun), Vec<UnifiedDiagnostic>> {
    let lower = lower_unified_source_to_program(file, src)?;
    let built = spine_build_program("unified_app", file, &lower.program)?;
    let vm_run = spine_run_program(file, &lower.program, entry_fn)?;
    Ok((lower, built, vm_run))
}

/// 检查 `schema.lock`（JSON 实体字节快照）是否发生成员拓宽；若有变更则产出 `W-OWN-LAYOUT-WIDENED`。
pub fn audit_schema_lock_widening(
    layouts: &BTreeMap<String, EntityLayoutReport>,
    schema_lock_json: &str,
) -> Vec<UnifiedDiagnostic> {
    let Ok(parsed) = serde_json::from_str::<BTreeMap<String, usize>>(schema_lock_json) else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for (entity_name, layout) in layouts {
        if let Some(&locked_bytes) = parsed.get(entity_name)
            && layout.optimal_packed_bytes > locked_bytes
        {
            warnings.push(UnifiedDiagnostic {
                code: "W-OWN-LAYOUT-WIDENED".to_string(),
                stage: STAGE_1_2.to_string(),
                file: "schema.lock".to_string(),
                line: 1,
                col: 1,
                message: format!(
                    "entity `{entity_name}` layout widened from {locked_bytes} B to {} B",
                    layout.optimal_packed_bytes
                ),
                derivation: vec![
                    format!("schema.lock expects `{entity_name}` <= {locked_bytes} bytes"),
                    format!("synthesized optimal layout is {} bytes", layout.optimal_packed_bytes),
                ],
                witness: Some(format!(
                    "{entity_name}: locked={locked_bytes}B, inferred={}B",
                    layout.optimal_packed_bytes
                )),
                fix_hint: "tighten `always`/`keep` field bounds or explicitly update `schema.lock`".to_string(),
            });
        }
    }
    warnings
}

#[derive(Debug, Clone)]
struct FnSigInfo {
    param_types: Vec<Option<Type>>,
    effects: BTreeSet<String>,
    calls_out: Vec<String>,
}

struct DirectLowerer {
    file: String,
    src: String,
    tokens: Vec<UnifiedToken>,
    pos: usize,
    diags: Vec<UnifiedDiagnostic>,
    records: Vec<RecordDecl>,
    enums: Vec<EnumDecl>,
    specs: Vec<crate::SpecConservesDecl>,
    effects: Vec<EffectDecl>,
    designs: Vec<DesignDecl>,
    functions: Vec<FnDecl>,
    bound_ops: BTreeSet<(String, String)>,
    port_ops_arg_bounds: BTreeMap<(String, String, usize), ValueInterval>,
    unit_names: BTreeSet<String>,
    expr_units: Vec<String>,
    enum_variants: BTreeMap<String, String>,
    record_fields: BTreeMap<String, Vec<String>>,
    decide_holes: Vec<UnifiedDecideHole>,
    field_intervals: BTreeMap<String, ValueInterval>,
    entity_layouts: BTreeMap<String, EntityLayoutReport>,
    inlay_annotations: Vec<UnifiedInlayAnnotation>,
    entities_lowered: usize,
    rules_lowered: usize,
    ports_lowered: usize,
    binds_lowered: usize,
    units_declared: Vec<String>,
    chained_comparisons_lowered: usize,
    placeholder_lambdas_lowered: usize,
    temp_counter: usize,
    fn_signatures: BTreeMap<String, FnSigInfo>,
}

impl DirectLowerer {
    fn peek(&self) -> Option<&UnifiedToken> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&UnifiedToken> {
        self.tokens.get(self.pos + offset)
    }

    fn current_span(&self) -> Span {
        if let Some(t) = self.peek() {
            Span::new(t.start, t.end, t.line, t.col)
        } else {
            Span::zero()
        }
    }

    fn bump(&mut self) -> Option<UnifiedToken> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(
            self.peek().map(|t| &t.kind),
            Some(UnifiedTokKind::Newline)
        ) {
            self.pos += 1;
        }
    }

    fn make_err(
        &self,
        code: &str,
        span: Span,
        msg: impl Into<String>,
        hint: impl Into<String>,
    ) -> UnifiedDiagnostic {
        let m = msg.into();
        let witness = self
            .src
            .lines()
            .nth(span.line.saturating_sub(1))
            .map(|l| format!("line {}: {}", span.line, l.trim()));
        UnifiedDiagnostic {
            code: code.to_string(),
            stage: STAGE_1_2.to_string(),
            file: self.file.clone(),
            line: span.line.max(1),
            col: span.col.max(1),
            message: m.clone(),
            derivation: vec![format!("unified direct lowering in `{}` at {}:{}", self.file, span.line, span.col), m],
            witness,
            fix_hint: hint.into(),
        }
    }

    fn fresh_temp(&mut self, prefix: &str) -> String {
        self.temp_counter += 1;
        format!("__{prefix}_{}", self.temp_counter)
    }

    fn parse_program(&mut self) -> Result<(), Vec<UnifiedDiagnostic>> {
        loop {
            self.skip_newlines();
            match self.peek().map(|t| &t.kind) {
                None | Some(UnifiedTokKind::Eof) => break,
                Some(UnifiedTokKind::Keyword(OmegaKeyword::Unit)) => self.parse_unit_decl()?,
                Some(UnifiedTokKind::Keyword(OmegaKeyword::Port)) => self.parse_port_decl()?,
                Some(UnifiedTokKind::Keyword(OmegaKeyword::Bind)) => self.parse_bind_decl()?,
                Some(UnifiedTokKind::LowerIdent(w)) if w == "pub" => {
                    self.bump();
                    self.skip_newlines();
                    match self.peek().map(|t| &t.kind) {
                        Some(UnifiedTokKind::UpperIdent(_)) => self.parse_entity_or_enum_decl(true)?,
                        Some(UnifiedTokKind::LowerIdent(_)) => self.parse_rule_decl(true, None)?,
                        _ => {
                            let sp = self.current_span();
                            return Err(vec![self.make_err(
                                "E-SYN-UNEXPECTED-TOKEN",
                                sp,
                                "expected entity or rule declaration after `pub`",
                                "write `pub Name { ... }` or `pub rule(arg: Type) -> Ret { ... }`",
                            )]);
                        }
                    }
                }
                Some(UnifiedTokKind::UpperIdent(_)) => self.parse_entity_or_enum_decl(false)?,
                Some(UnifiedTokKind::LowerIdent(_)) => self.parse_rule_decl(false, None)?,
                _ => {
                    let tok = self.peek().cloned();
                    let sp = self.current_span();
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        sp,
                        format!("unexpected top-level token {:?}", tok.map(|t| t.kind)),
                        "top-level declarations must be Entity (`UpperIdent`), Causal Rule (`lower_ident(...)`), `port`, `bind`, or `unit`",
                    )]);
                }
            }
        }
        Ok(())
    }

    fn parse_unit_decl(&mut self) -> Result<(), Vec<UnifiedDiagnostic>> {
        self.bump(); // `unit`
        loop {
            let Some(tok) = self.peek().cloned() else { break };
            if let UnifiedTokKind::UpperIdent(name) = tok.kind {
                self.bump();
                self.unit_names.insert(name.clone());
                self.units_declared.push(name);
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Eq)) {
                    self.bump();
                    while let Some(t) = self.peek() {
                        if matches!(t.kind, UnifiedTokKind::Newline | UnifiedTokKind::Eof | UnifiedTokKind::Comma) {
                            break;
                        }
                        self.bump();
                    }
                }
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                    self.bump();
                    continue;
                }
                break;
            } else {
                let sp = self.current_span();
                return Err(vec![self.make_err(
                    "E-LEX-CASE-VIOLATION",
                    sp,
                    "unit declaration name must be UpperIdent (e.g. `unit USD`)",
                    "capitalize physical or currency unit names in PascalCase",
                )]);
            }
        }
        Ok(())
    }

    fn parse_port_decl(&mut self) -> Result<(), Vec<UnifiedDiagnostic>> {
        let port_tok = self.bump().expect("port");
        let port_span = Span::new(port_tok.start, port_tok.end, port_tok.line, port_tok.col);
        let port_name = match self.bump() {
            Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(n), .. }) => n,
            _ => {
                return Err(vec![self.make_err(
                    "E-SYN-UNEXPECTED-TOKEN",
                    port_span,
                    "expected UpperIdent port name after `port`",
                    "declare port boundary as `port Net { ... }` or `port Net:`",
                )]);
            }
        };

        let uses_brace = self.consume_block_opener()?;
        let mut ops: Vec<EffectOp> = Vec::new();
        let mut port_always_bounds: BTreeMap<String, ValueInterval> = BTreeMap::new();

        while !self.at_block_end(uses_brace) {
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                break;
            }
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Keyword(OmegaKeyword::Always))) {
                self.bump();
                let mut bounds = BTreeMap::new();
                let cond = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                collect_interval_constraints(&cond, &mut bounds);
                for (var, iv) in bounds {
                    port_always_bounds.insert(var, iv);
                }
                self.skip_newlines();
                continue;
            }

            let op_tok = self.peek().cloned();
            let op_span = self.current_span();
            let op_name = match op_tok.map(|t| t.kind) {
                Some(UnifiedTokKind::LowerIdent(n)) => {
                    self.bump();
                    n
                }
                _ => {
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        op_span,
                        "expected operation name inside `port` block",
                        "declare operation signatures as `op_name(arg: Type) -> RetType`",
                    )]);
                }
            };

            let (params, missing_sig) = self.parse_param_list(true)?;
            // FE-04: 端口操作所有参数强制显式类型契约
            if missing_sig {
                return Err(vec![self.make_err(
                    "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED",
                    op_span,
                    format!(
                        "`port {port_name}.{op_name}` must declare explicit parameter types across the world boundary"
                    ),
                    "annotate every `port` parameter explicitly, e.g. `(id: Int) -> Int`",
                )]);
            }

            let ret_ty = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Arrow)) {
                self.bump();
                self.parse_type()?
            } else {
                // FE-04: 如果端口操作有返回值或无 `->`，默认为 `Int` / 需要显式契约
                // 无 `->` 视为显式 Unit，仅当未写返回箭头且非过程时记录为 Named("Unit") 或要求明确 `->`
                Type::Named("Unit".to_string())
            };

            // FE-05: 如端口参数类型是 NarrowBounded 或由端口 always/字面量约定，记录接口上界
            for (pidx, p) in params.iter().enumerate() {
                if let Type::Generic { name, args } = &p.ty
                    && name == "Bounded"
                    && args.len() == 2
                {
                    if let (Ok(lo), Ok(hi)) = (args[0].as_str().parse::<i128>(), args[1].as_str().parse::<i128>()) {
                        self.port_ops_arg_bounds.insert(
                            (port_name.clone(), op_name.clone(), pidx),
                            ValueInterval::new(lo, hi),
                        );
                    }
                }
            }

            ops.push(EffectOp {
                name: op_name,
                params,
                ret_ty,
                span: op_span,
            });
            self.skip_newlines();
        }
        self.consume_block_closer(uses_brace)?;

        for op in &ops {
            for (pidx, p) in op.params.iter().enumerate() {
                if let Some(iv) = port_always_bounds.get(&p.name) {
                    self.port_ops_arg_bounds
                        .insert((port_name.clone(), op.name.clone(), pidx), *iv);
                }
            }
        }

        self.effects.push(EffectDecl {
            name: port_name,
            ops,
            span: port_span,
        });
        self.ports_lowered += 1;
        Ok(())
    }

    fn parse_bind_decl(&mut self) -> Result<(), Vec<UnifiedDiagnostic>> {
        let bind_tok = self.bump().expect("bind");
        let bind_span = Span::new(bind_tok.start, bind_tok.end, bind_tok.line, bind_tok.col);
        let port_name = match self.bump() {
            Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(n), .. }) => n,
            _ => {
                return Err(vec![self.make_err(
                    "E-SYN-UNEXPECTED-TOKEN",
                    bind_span,
                    "expected UpperIdent port name after `bind`",
                    "write `bind PortName { op(x) = ... }`",
                )]);
            }
        };

        let uses_brace = self.consume_block_opener()?;
        while !self.at_block_end(uses_brace) {
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                break;
            }
            let op_span = self.current_span();
            let op_name = match self.bump() {
                Some(UnifiedToken { kind: UnifiedTokKind::LowerIdent(n), .. }) => n,
                _ => {
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        op_span,
                        "expected bound operation rule inside `bind`",
                        "implement operations as `op_name(param) = expr`",
                    )]);
                }
            };
            let (mut params, _) = self.parse_param_list(false)?;
            let mut explicit_ret = None;
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Arrow)) {
                self.bump();
                explicit_ret = Some(self.parse_type()?);
            }
            // 从对应 port 中继承显式契约类型
            if let Some(eff) = self.effects.iter().find(|e| e.name == port_name)
                && let Some(op) = eff.ops.iter().find(|o| o.name == op_name)
            {
                for (p, port_p) in params.iter_mut().zip(op.params.iter()) {
                    if p.ty == Type::Named("_Inferred".to_string()) {
                        p.ty = port_p.ty.clone();
                    }
                }
                if explicit_ret.is_none() {
                    explicit_ret = Some(op.ret_ty.clone());
                }
            }
            for p in &mut params {
                if p.ty == Type::Named("_Inferred".to_string()) {
                    p.ty = Type::Int;
                }
            }
            let body = self.parse_rule_body(&params.iter().map(|p| p.name.clone()).collect(), false, &op_name)?;
            let ret_ty = explicit_ret.unwrap_or(Type::Int);
            let synth_name = format!("__bind_{port_name}_{op_name}");
            self.bound_ops.insert((port_name.clone(), op_name));
            self.functions.push(FnDecl {
                name: synth_name,
                type_params: Vec::new(),
                params,
                ret_ty,
                effects: BTreeSet::new(),
                body,
                span: op_span,
            });
            self.skip_newlines();
        }
        self.consume_block_closer(uses_brace)?;
        self.binds_lowered += 1;
        Ok(())
    }

    fn parse_entity_or_enum_decl(&mut self, is_exported: bool) -> Result<(), Vec<UnifiedDiagnostic>> {
        let name_tok = self.bump().expect("upper ident");
        let name_span = Span::new(name_tok.start, name_tok.end, name_tok.line, name_tok.col);
        let entity_name = match name_tok.kind {
            UnifiedTokKind::UpperIdent(s) => s,
            _ => unreachable!(),
        };

        // Case 1: Sum Enum shorthand: `Status = Open | Closed | Frozen`
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Eq)) {
            self.bump();
            let mut variants = Vec::new();
            loop {
                match self.bump() {
                    Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(v), .. }) => {
                        self.enum_variants.insert(v.clone(), entity_name.clone());
                        variants.push(v);
                    }
                    _ => {
                        return Err(vec![self.make_err(
                            "E-SYN-UNEXPECTED-TOKEN",
                            name_span,
                            format!("expected UpperIdent variant in sum type `{entity_name}`"),
                            "write sum variants in PascalCase separated by `|`, e.g. `Status = Open | Closed`",
                        )]);
                    }
                }
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Pipe)) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.enums.push(EnumDecl {
                name: entity_name,
                variants,
                span: name_span,
            });
            return Ok(());
        }

        // Case 2: Tuple-style value record schema: `Point(x: Int, y: Int)`
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LParen))
            && !matches!(
                self.peek_at(1).map(|t| &t.kind),
                Some(UnifiedTokKind::LBrace | UnifiedTokKind::Colon)
            )
            && self.peek_looks_like_record_schema()
        {
            let (params, _) = self.parse_param_list(false)?;
            let fields: Vec<RecordField> = params
                .into_iter()
                .map(|p| RecordField {
                    name: p.name,
                    ty: if p.ty == Type::Named("_Inferred".to_string()) {
                        Type::Int
                    } else {
                        p.ty
                    },
                    span: p.span,
                })
                .collect();
            self.record_fields.insert(
                entity_name.clone(),
                fields.iter().map(|f| f.name.clone()).collect(),
            );
            self.records.push(RecordDecl {
                name: entity_name,
                fields,
                span: name_span,
            });
            self.entities_lowered += 1;
            return Ok(());
        }

        // Case 3: Full Unified Entity (`Vault { ... }` or `Vault:\n  ...`)
        let uses_brace = self.consume_block_opener()?;
        let mut states: Vec<DesignStateDecl> = Vec::new();
        let mut field_names: BTreeSet<String> = BTreeSet::new();
        let mut specs: Vec<DesignSpecItem> = Vec::new();
        let mut transitions: Vec<DesignOnDecl> = Vec::new();
        let mut intervals: BTreeMap<String, ValueInterval> = BTreeMap::new();
        let mut keep_chains: Vec<(Vec<String>, Option<i128>)> = Vec::new();
        let mut invariants_count = 0usize;

        while !self.at_block_end(uses_brace) {
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                break;
            }
            let member_exported = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LowerIdent(w)) if w == "pub") {
                self.bump();
                true
            } else {
                is_exported
            };

            match self.peek().map(|t| &t.kind) {
                Some(UnifiedTokKind::Keyword(OmegaKeyword::Always)) => {
                    self.bump();
                    let pred = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                    collect_interval_constraints(&pred, &mut intervals);
                    specs.push(DesignSpecItem::Must(pred));
                    invariants_count += 1;
                }
                Some(UnifiedTokKind::Keyword(OmegaKeyword::Never)) => {
                    self.bump();
                    let pred = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                    collect_negated_interval_constraints(&pred, &mut intervals);
                    specs.push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(pred))));
                    invariants_count += 1;
                }
                Some(UnifiedTokKind::Keyword(OmegaKeyword::Keep)) => {
                    self.bump();
                    let (vars, bound_opt) = self.parse_keep_law()?;
                    if vars.len() == 1 {
                        specs.push(DesignSpecItem::ConservesSingle(vars[0].clone()));
                    } else if vars.len() >= 2 {
                        for pair in vars.windows(2) {
                            specs.push(DesignSpecItem::ConservesPair(
                                pair[0].clone(),
                                pair[1].clone(),
                            ));
                        }
                    }
                    keep_chains.push((vars, bound_opt));
                    invariants_count += 1;
                }
                Some(UnifiedTokKind::Pipe) => {
                    // Sum variant declarations inside entity
                    self.bump();
                    if let Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(v), .. }) = self.bump() {
                        self.enum_variants.insert(v, entity_name.clone());
                    }
                }
                Some(UnifiedTokKind::LowerIdent(_)) => {
                    // Distinguish field declaration(s) vs causal transition / entity rule
                    let is_method = matches!(
                        self.peek_at(1).map(|t| &t.kind),
                        Some(UnifiedTokKind::LParen | UnifiedTokKind::Lt)
                    );
                    if is_method {
                        let tok = self.bump().expect("lower ident");
                        let m_span = Span::new(tok.start, tok.end, tok.line, tok.col);
                        let m_name = match tok.kind {
                            UnifiedTokKind::LowerIdent(s) => s,
                            _ => unreachable!(),
                        };
                        let (mut params, missing_sig) = self.parse_param_list(member_exported)?;
                        if member_exported && missing_sig {
                            return Err(vec![self.make_err(
                                "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED",
                                m_span,
                                format!("exported entity rule `{entity_name}.{m_name}` requires explicit parameter types"),
                                "annotate exported rule parameters explicitly, e.g. `(amt: Int)`",
                            )]);
                        }

                        // FE-03: 参数不得遮蔽当前实体的任何字段！
                        for p in &params {
                            if field_names.contains(&p.name) {
                                return Err(vec![self.make_err(
                                    "E-SCOPE-FIELD-SHADOW",
                                    p.span,
                                    format!(
                                        "parameter `{}` in `{entity_name}.{m_name}` shadows entity field `{}`",
                                        p.name, p.name
                                    ),
                                    format!("rename parameter `{}` so entity field `{}` stays unambiguous", p.name, p.name),
                                )]);
                            }
                        }

                        let explicit_ret = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Arrow)) {
                            self.bump();
                            Some(self.parse_type()?)
                        } else {
                            None
                        };

                        let guard = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Keyword(OmegaKeyword::When))) {
                            self.bump();
                            Some(self.parse_expr_stopping_before_block(&BTreeSet::new())?)
                        } else {
                            None
                        };

                        let is_pure_eq_rule = matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Eq))
                            || (explicit_ret.is_some() && guard.is_none());

                        if is_pure_eq_rule {
                            // 实体内只读纯计算规则（FE-03 严格禁止局部赋值与字段同名、禁止字段变更）
                            let param_set: BTreeSet<String> = params.iter().map(|p| p.name.clone()).collect();
                            let body = self.parse_rule_body_with_entity_guard(
                                &param_set,
                                &field_names,
                                true,
                                &format!("{entity_name}.{m_name}"),
                            )?;
                            for p in &mut params {
                                if p.ty == Type::Named("_Inferred".to_string()) {
                                    p.ty = Type::Int;
                                }
                            }
                            self.functions.push(FnDecl {
                                name: format!("{}_{}", to_snake_case(&entity_name), m_name),
                                type_params: Vec::new(),
                                params,
                                ret_ty: explicit_ret.unwrap_or(Type::Int),
                                effects: BTreeSet::new(),
                                body,
                                span: m_span,
                            });
                        } else {
                            let updates = self.parse_entity_transition_body(&field_names, &params, m_span)?;
                            let (param_name, param_ty) = if let Some(first_p) = params.into_iter().next() {
                                let ty = if first_p.ty == Type::Named("_Inferred".to_string()) {
                                    Type::Int
                                } else {
                                    first_p.ty
                                };
                                (first_p.name, ty)
                            } else {
                                ("_unit".to_string(), Type::Int)
                            };
                            transitions.push(DesignOnDecl {
                                cmd_name: to_pascal_case(&m_name),
                                param_name,
                                param_ty,
                                guard,
                                updates,
                                span: m_span,
                            });
                        }
                    } else {
                        // Parse comma-separated field declarations on this line
                        loop {
                            let f_tok = match self.bump() {
                                Some(t @ UnifiedToken { kind: UnifiedTokKind::LowerIdent(_), .. }) => t,
                                _ => {
                                    let sp = self.current_span();
                                    return Err(vec![self.make_err(
                                        "E-SYN-UNEXPECTED-TOKEN",
                                        sp,
                                        "expected lowercase field name in entity",
                                        "declare fields in snake_case, e.g. `buyer = 100`",
                                    )]);
                                }
                            };
                            let f_span = Span::new(f_tok.start, f_tok.end, f_tok.line, f_tok.col);
                            let fname = match f_tok.kind {
                                UnifiedTokKind::LowerIdent(s) => s,
                                _ => unreachable!(),
                            };
                            let ty = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Colon)) {
                                self.bump();
                                self.parse_type()?
                            } else {
                                Type::Int
                            };
                            let init = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Eq)) {
                                self.bump();
                                let init_expr = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                                eval_const_i128(&init_expr).unwrap_or(0)
                            } else {
                                0
                            };
                            field_names.insert(fname.clone());
                            intervals
                                .entry(fname.clone())
                                .or_insert(ValueInterval::new(i128::MIN, i128::MAX));
                            states.push(DesignStateDecl {
                                name: fname,
                                ty,
                                init,
                                span: f_span,
                            });
                            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                                self.bump();
                                continue;
                            }
                            break;
                        }
                    }
                }
                _ => {
                    let sp = self.current_span();
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        sp,
                        "unexpected token inside entity declaration",
                        "entities contain fields, `always`/`keep`/`never` laws, or causal transitions",
                    )]);
                }
            }
            self.skip_newlines();
        }
        self.consume_block_closer(uses_brace)?;

        // FE-05: 结合 N 元 (n >= 2, incl. 3+ party) Karr × 模板多面体推导紧致上界与 OptimalRustInt
        let init_map: BTreeMap<String, i128> =
            states.iter().map(|s| (s.name.clone(), s.init)).collect();
        for (terms, explicit_cap) in &keep_chains {
            let all_nonneg = terms
                .iter()
                .all(|t| intervals.get(t).is_some_and(|iv| iv.lo >= 0));
            if all_nonneg && terms.len() >= 2 {
                let sum_init: i128 = terms
                    .iter()
                    .filter_map(|t| init_map.get(t).copied())
                    .fold(0i128, |acc, v| acc.saturating_add(v));
                let cap = explicit_cap.unwrap_or(sum_init);
                if cap >= 0 {
                    for t in terms {
                        if let Some(iv) = intervals.get_mut(t) {
                            *iv = iv.intersect(ValueInterval::new(0, cap));
                        }
                    }
                }
            }
        }

        if !states.is_empty() {
            let named_ivs: Vec<(String, ValueInterval)> = states
                .iter()
                .map(|s| {
                    let iv = intervals
                        .get(&s.name)
                        .copied()
                        .unwrap_or(ValueInterval::new(i128::MIN, i128::MAX));
                    self.field_intervals
                        .insert(format!("{entity_name}.{}", s.name), iv);
                    (s.name.clone(), iv)
                })
                .collect();
            let layout = synthesize_entity_layout(&entity_name, &named_ivs, None);
            let wall2_badge = if invariants_count > 0 && !transitions.is_empty() {
                " ✓ Wall2"
            } else {
                ""
            };
            for s in &states {
                let iv = intervals
                    .get(&s.name)
                    .copied()
                    .unwrap_or(ValueInterval::new(i128::MIN, i128::MAX));
                let opt = synthesize_optimal_int(iv);
                let label = format!(": {} [{}..={}]{wall2_badge}", opt.rust_type_name(), iv.lo, iv.hi);
                self.inlay_annotations.push(UnifiedInlayAnnotation {
                    line: s.span.line,
                    col: s.span.col + s.name.len(),
                    label,
                    tooltip: format!(
                        "Unified Gift synthesized width `{}` covering `[{}..={}]` inside entity `{entity_name}`",
                        opt.rust_type_name(),
                        iv.lo,
                        iv.hi
                    ),
                });
            }
            self.entity_layouts.insert(entity_name.clone(), layout);
        }

        if transitions.is_empty() && specs.is_empty() {
            let fields: Vec<RecordField> = states
                .into_iter()
                .map(|s| RecordField {
                    name: s.name,
                    ty: s.ty,
                    span: s.span,
                })
                .collect();
            self.record_fields.insert(
                entity_name.clone(),
                fields.iter().map(|f| f.name.clone()).collect(),
            );
            self.records.push(RecordDecl {
                name: entity_name,
                fields,
                span: name_span,
            });
        } else {
            self.designs.push(DesignDecl {
                name: entity_name,
                states,
                transitions,
                specs,
                span: name_span,
            });
        }

        self.entities_lowered += 1;
        Ok(())
    }

    fn parse_keep_law(&mut self) -> Result<(Vec<String>, Option<i128>), Vec<UnifiedDiagnostic>> {
        let mut vars = Vec::new();
        loop {
            match self.bump() {
                Some(UnifiedToken { kind: UnifiedTokKind::LowerIdent(v), .. }) => vars.push(v),
                _ => {
                    let sp = self.current_span();
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        sp,
                        "expected field identifier inside `keep` conservation law",
                        "write conservation laws as `keep a + b + c` or `keep a + b <= 255`",
                    )]);
                }
            }
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Plus)) {
                self.bump();
            } else {
                break;
            }
        }
        let mut bound = None;
        if matches!(
            self.peek().map(|t| &t.kind),
            Some(UnifiedTokKind::Le | UnifiedTokKind::EqEq)
        ) {
            self.bump();
            let rhs = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
            bound = eval_const_i128(&rhs);
        }
        Ok((vars, bound))
    }

    fn parse_entity_transition_body(
        &mut self,
        field_names: &BTreeSet<String>,
        params: &[Param],
        header_span: Span,
    ) -> Result<Vec<(String, Expr)>, Vec<UnifiedDiagnostic>> {
        let param_set: BTreeSet<String> = params.iter().map(|p| p.name.clone()).collect();
        let uses_brace = self.consume_block_opener()?;
        let mut updates: Vec<(String, Expr)> = Vec::new();

        while !self.at_block_end(uses_brace) {
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                break;
            }
            let stmt_tok = self.bump().expect("stmt");
            let sp = Span::new(stmt_tok.start, stmt_tok.end, stmt_tok.line, stmt_tok.col);
            let target = match stmt_tok.kind {
                UnifiedTokKind::LowerIdent(n) => n,
                _ => {
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        sp,
                        "expected field update statement inside entity transition",
                        "mutate entity fields via `field += amt`, `field -= amt`, or `field = expr`",
                    )]);
                }
            };

            // FE-03: 禁止带冒号局部绑定遮蔽字段，也禁止在转换体中篡改外部参数
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Colon)) {
                if field_names.contains(&target) {
                    return Err(vec![self.make_err(
                        "E-SCOPE-FIELD-SHADOW",
                        sp,
                        format!("local declaration `{target}` shadows entity field `{target}`"),
                        "rename local binding so it does not match any entity field",
                    )]);
                }
                self.bump();
                let _ty = self.parse_type()?;
            }

            if param_set.contains(&target) {
                return Err(vec![self.make_err(
                    "E-MUT-EXTERNAL-PARAM-FORBIDDEN",
                    sp,
                    format!("cannot mutate external parameter `{target}`"),
                    "only declared fields of the enclosing entity may be mutated in transitions",
                )]);
            }

            let op_tok = self.bump();
            match op_tok.as_ref().map(|t| &t.kind) {
                Some(UnifiedTokKind::PlusEq) => {
                    if !field_names.contains(&target) {
                        return Err(vec![self.make_err(
                            "E-MUT-OUTSIDE-ENTITY",
                            sp,
                            format!("`{target} += ...` does not refer to a declared field of this entity"),
                            "declare the field inside the entity block before mutating it",
                        )]);
                    }
                    let rhs = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                    updates.push((
                        target.clone(),
                        Expr::BinOp {
                            op: BinOp::CheckedAdd,
                            lhs: Box::new(Expr::Var(target)),
                            rhs: Box::new(rhs),
                        },
                    ));
                }
                Some(UnifiedTokKind::MinusEq) => {
                    if !field_names.contains(&target) {
                        return Err(vec![self.make_err(
                            "E-MUT-OUTSIDE-ENTITY",
                            sp,
                            format!("`{target} -= ...` does not refer to a declared field of this entity"),
                            "declare the field inside the entity block before mutating it",
                        )]);
                    }
                    let rhs = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                    updates.push((
                        target.clone(),
                        Expr::BinOp {
                            op: BinOp::CheckedSub,
                            lhs: Box::new(Expr::Var(target)),
                            rhs: Box::new(rhs),
                        },
                    ));
                }
                Some(UnifiedTokKind::Eq) => {
                    if !field_names.contains(&target) {
                        return Err(vec![self.make_err(
                            "E-MUT-OUTSIDE-ENTITY",
                            sp,
                            format!("`{target} = ...` inside transition targets undeclared variable"),
                            "assign only declared entity fields inside causal transitions",
                        )]);
                    }
                    let rhs = self.parse_expr_stopping_before_block(&BTreeSet::new())?;
                    updates.push((target, rhs));
                }
                _ => {
                    return Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        header_span,
                        "expected `+=`, `-=`, or `=` in entity transition update",
                        "write transitions using `field -= amt` / `field += amt`",
                    )]);
                }
            }
            self.skip_newlines();
        }
        self.consume_block_closer(uses_brace)?;
        Ok(updates)
    }

    fn parse_rule_decl(
        &mut self,
        is_exported: bool,
        entity_ctx: Option<&BTreeSet<String>>,
    ) -> Result<(), Vec<UnifiedDiagnostic>> {
        let name_tok = self.bump().expect("lower ident");
        let rule_span = Span::new(name_tok.start, name_tok.end, name_tok.line, name_tok.col);
        let rule_name = match name_tok.kind {
            UnifiedTokKind::LowerIdent(s) => s,
            _ => unreachable!(),
        };

        let type_params = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Lt)) {
            self.parse_type_params()?
        } else {
            Vec::new()
        };

        let (params, missing_sig) = self.parse_param_list(is_exported)?;
        if is_exported && missing_sig {
            return Err(vec![self.make_err(
                "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED",
                rule_span,
                format!("exported causal rule `{rule_name}` must declare explicit parameter types"),
                "annotate every exported rule parameter, e.g. `(x: Int) -> Int`",
            )]);
        }

        let explicit_ret = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Arrow)) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };

        let param_set: BTreeSet<String> = params.iter().map(|p| p.name.clone()).collect();
        let empty_fields = BTreeSet::new();
        let fields = entity_ctx.unwrap_or(&empty_fields);
        let body = self.parse_rule_body_with_entity_guard(&param_set, fields, false, &rule_name)?;

        // 检查实体内规则直接自递归是否合法（无多态扩张）
        check_no_poly_recursion(&rule_name, &type_params, &body, rule_span, self)?;

        self.rules_lowered += 1;
        let inferred_ret = explicit_ret.unwrap_or_else(|| Type::Named("_Inferred".to_string()));
        self.functions.push(FnDecl {
            name: rule_name,
            type_params,
            params,
            ret_ty: inferred_ret,
            effects: BTreeSet::new(),
            body,
            span: rule_span,
        });
        Ok(())
    }

    fn parse_rule_body(
        &mut self,
        param_names: &BTreeSet<String>,
        allow_entity_mutation: bool,
        fn_name: &str,
    ) -> Result<Block, Vec<UnifiedDiagnostic>> {
        let empty = BTreeSet::new();
        self.parse_rule_body_with_entity_guard(param_names, &empty, allow_entity_mutation, fn_name)
    }

    fn parse_rule_body_with_entity_guard(
        &mut self,
        param_names: &BTreeSet<String>,
        entity_fields: &BTreeSet<String>,
        strict_no_entity_field_shadow: bool,
        fn_name: &str,
    ) -> Result<Block, Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Eq)) {
            self.bump();
            self.skip_newlines();
            match self.peek().map(|t| &t.kind) {
                Some(UnifiedTokKind::LBrace) => {
                    return self.parse_block_body(true, param_names, entity_fields, strict_no_entity_field_shadow, fn_name);
                }
                Some(UnifiedTokKind::Indent) => {
                    return self.parse_block_body(false, param_names, entity_fields, strict_no_entity_field_shadow, fn_name);
                }
                _ => {
                    let expr = self.parse_expr_in_ctx(fn_name, &BTreeSet::new())?;
                    return Ok(Block {
                        stmts: Vec::new(),
                        tail: Some(Box::new(expr)),
                        span: sp,
                    });
                }
            }
        }

        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LBrace)) {
            return self.parse_block_body(true, param_names, entity_fields, strict_no_entity_field_shadow, fn_name);
        }
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Colon)) {
            self.bump();
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Newline)) {
                self.bump();
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Indent)) {
                    return self.parse_block_body(false, param_names, entity_fields, strict_no_entity_field_shadow, fn_name);
                }
            }
            let expr = self.parse_expr_in_ctx(fn_name, &BTreeSet::new())?;
            return Ok(Block {
                stmts: Vec::new(),
                tail: Some(Box::new(expr)),
                span: sp,
            });
        }

        Err(vec![self.make_err(
            "E-SYN-UNEXPECTED-TOKEN",
            sp,
            format!("expected `=`, `{{`, or `:` to start body of `{fn_name}`"),
            "define rules as `rule(x) = expr`, `rule(x) { ... }`, or `rule(x):\\n  ...`",
        )])
    }

    fn parse_block_body(
        &mut self,
        uses_brace: bool,
        param_names: &BTreeSet<String>,
        entity_fields: &BTreeSet<String>,
        strict_no_entity_field_shadow: bool,
        fn_name: &str,
    ) -> Result<Block, Vec<UnifiedDiagnostic>> {
        let block_span = self.current_span();
        if uses_brace {
            self.bump(); // `{`
        } else {
            self.bump(); // `Indent`
        }
        let mut stmts: Vec<Stmt> = Vec::new();
        let mut tail: Option<Box<Expr>> = None;
        let mut guarded_vars: BTreeSet<String> = BTreeSet::new();

        while !self.at_block_end(uses_brace) {
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                break;
            }
            let st_span = self.current_span();

            // 检查是否是局部绑定 `ident [: Type] = expr` 或非法参数/外部变更 `ident += / -= / =`
            if let Some(UnifiedTokKind::LowerIdent(ident)) = self.peek().map(|t| &t.kind).cloned() {
                if matches!(
                    self.peek_at(1).map(|t| &t.kind),
                    Some(UnifiedTokKind::PlusEq | UnifiedTokKind::MinusEq | UnifiedTokKind::StarEq)
                ) {
                    if param_names.contains(&ident) {
                        return Err(vec![self.make_err(
                            "E-MUT-EXTERNAL-PARAM-FORBIDDEN",
                            st_span,
                            format!("cannot mutate parameter `{ident}` inside pure causal rule `{fn_name}`"),
                            "compute a fresh binding instead of mutating parameters",
                        )]);
                    }
                    return Err(vec![self.make_err(
                        "E-MUT-OUTSIDE-ENTITY",
                        st_span,
                        format!("compound mutation on `{ident}` is forbidden outside entity transitions"),
                        "only own fields inside entity transitions support `+=` / `-=`",
                    )]);
                }

                let is_typed_bind = matches!(self.peek_at(1).map(|t| &t.kind), Some(UnifiedTokKind::Colon));
                let is_untyped_bind = matches!(self.peek_at(1).map(|t| &t.kind), Some(UnifiedTokKind::Eq));
                if is_typed_bind || is_untyped_bind {
                    if strict_no_entity_field_shadow && entity_fields.contains(&ident) {
                        return Err(vec![self.make_err(
                            "E-SCOPE-FIELD-SHADOW",
                            st_span,
                            format!("local variable `{ident}` inside `{fn_name}` shadows entity field `{ident}`"),
                            format!("choose a distinct local name instead of `{ident}`"),
                        )]);
                    }
                    if param_names.contains(&ident) {
                        return Err(vec![self.make_err(
                            "E-MUT-EXTERNAL-PARAM-FORBIDDEN",
                            st_span,
                            format!("cannot reassign external parameter `{ident}` inside `{fn_name}`"),
                            "parameters are 100% immutable; introduce a new local binding name",
                        )]);
                    }
                    self.bump(); // ident
                    let ty = if is_typed_bind {
                        self.bump(); // `:`
                        Some(self.parse_type()?)
                    } else {
                        None
                    };
                    if !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Eq)) {
                        return Err(vec![self.make_err(
                            "E-SYN-UNEXPECTED-TOKEN",
                            st_span,
                            "expected `=` after local type annotation",
                            "write `x: Int = expr`",
                        )]);
                    }
                    self.bump(); // `=`
                    let val = self.parse_expr_in_ctx(fn_name, &guarded_vars)?;
                    stmts.push(Stmt::Let {
                        name: ident,
                        ty,
                        value: val,
                        span: st_span,
                    });
                    self.skip_newlines();
                    continue;
                }
            }

            // Otherwise parse statement expression; if more statements follow, push `Stmt::Expr`, else keep as `tail`
            let expr = self.parse_expr_in_ctx(fn_name, &guarded_vars)?;
            if let Expr::If { cond, .. } = &expr {
                collect_positive_guarded_vars(cond, &mut guarded_vars);
            }
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                tail = Some(Box::new(expr));
                break;
            } else {
                stmts.push(Stmt::Expr { expr, span: st_span });
            }
        }

        self.consume_block_closer(uses_brace)?;
        Ok(Block {
            stmts,
            tail,
            span: block_span,
        })
    }

    fn consume_block_opener(&mut self) -> Result<bool, Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        match self.peek().map(|t| &t.kind) {
            Some(UnifiedTokKind::LBrace) => {
                self.bump();
                Ok(true)
            }
            Some(UnifiedTokKind::Colon) => {
                self.bump();
                self.skip_newlines();
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Indent)) {
                    self.bump();
                    Ok(false)
                } else {
                    Err(vec![self.make_err(
                        "E-SYN-UNEXPECTED-TOKEN",
                        sp,
                        "expected indented block after `:` header",
                        "indent block contents by 2 spaces or use `{ ... }` braces",
                    )])
                }
            }
            _ => Err(vec![self.make_err(
                "E-SYN-UNEXPECTED-TOKEN",
                sp,
                "expected `{` or `:` block opener",
                "use `{ ... }` braces (recommended) or `:` with 2-space indentation",
            )]),
        }
    }

    fn at_block_end(&self, uses_brace: bool) -> bool {
        match self.peek().map(|t| &t.kind) {
            None | Some(UnifiedTokKind::Eof) => true,
            Some(UnifiedTokKind::RBrace) if uses_brace => true,
            Some(UnifiedTokKind::Dedent) if !uses_brace => true,
            _ => false,
        }
    }

    fn consume_block_closer(&mut self, uses_brace: bool) -> Result<(), Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        if uses_brace {
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RBrace)) {
                self.bump();
                Ok(())
            } else {
                Err(vec![self.make_err(
                    "E-SYN-UNCLOSED-DELIMITER",
                    sp,
                    "expected closing `}` for block",
                    "add matching `}`",
                )])
            }
        } else {
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Dedent)) {
                self.bump();
            }
            Ok(())
        }
    }

    fn peek_looks_like_record_schema(&self) -> bool {
        let mut idx = self.pos + 1;
        while let Some(tok) = self.tokens.get(idx) {
            if tok.kind == UnifiedTokKind::RParen {
                return !matches!(
                    self.tokens.get(idx + 1).map(|t| &t.kind),
                    Some(UnifiedTokKind::Eq | UnifiedTokKind::Arrow | UnifiedTokKind::LBrace)
                );
            }
            idx += 1;
        }
        false
    }

    fn parse_param_list(
        &mut self,
        _check_missing: bool,
    ) -> Result<(Vec<Param>, bool), Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        if !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LParen)) {
            return Err(vec![self.make_err(
                "E-SYN-UNEXPECTED-TOKEN",
                sp,
                "expected `(` for parameter list",
                "enclose parameters in parentheses `(a, b)`",
            )]);
        }
        self.bump();
        let mut params = Vec::new();
        let mut any_missing_type = false;

        while !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen | UnifiedTokKind::Eof) | None) {
            let p_tok = self.bump().expect("param name");
            let p_span = Span::new(p_tok.start, p_tok.end, p_tok.line, p_tok.col);
            let name = match p_tok.kind {
                UnifiedTokKind::LowerIdent(s) => s,
                _ => {
                    return Err(vec![self.make_err(
                        "E-LEX-CASE-VIOLATION",
                        p_span,
                        "parameter names must be lowercase snake_case",
                        "rename parameter to snake_case",
                    )]);
                }
            };
            let ty = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Colon)) {
                self.bump();
                self.parse_type()?
            } else {
                any_missing_type = true;
                Type::Named("_Inferred".to_string())
            };
            params.push(Param {
                name,
                ty,
                span: p_span,
            });
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                self.bump();
            } else {
                break;
            }
        }

        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
            self.bump();
            Ok((params, any_missing_type))
        } else {
            Err(vec![self.make_err(
                "E-SYN-UNCLOSED-DELIMITER",
                sp,
                "expected `)` closing parameter list",
                "close parameter list with `)`",
            )])
        }
    }

    fn parse_type_params(&mut self) -> Result<Vec<String>, Vec<UnifiedDiagnostic>> {
        self.bump(); // `<`
        let mut tps = Vec::new();
        while !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Gt | UnifiedTokKind::Eof) | None) {
            if let Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(tp), .. }) = self.bump() {
                tps.push(tp);
            }
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                self.bump();
            } else {
                break;
            }
        }
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Gt)) {
            self.bump();
        }
        Ok(tps)
    }

    fn parse_type(&mut self) -> Result<Type, Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LParen)) {
            self.bump();
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                self.bump();
                return Ok(Type::Named("Unit".to_string()));
            }
            let inner = self.parse_type()?;
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                self.bump();
            }
            return Ok(inner);
        }

        let name = match self.bump() {
            Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(s), .. }) => s,
            _ => {
                return Err(vec![self.make_err(
                    "E-SYN-UNEXPECTED-TOKEN",
                    sp,
                    "expected UpperIdent type name",
                    "types begin with uppercase PascalCase letter (`Int`, `Bool`, `String`)",
                )]);
            }
        };

        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Lt)) {
            self.bump();
            let mut args = Vec::new();
            while !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Gt | UnifiedTokKind::Eof) | None) {
                if let Some(UnifiedToken { kind: UnifiedTokKind::IntLit(v), .. }) = self.peek().cloned() {
                    self.bump();
                    args.push(Type::Named(v.to_string()));
                } else {
                    args.push(self.parse_type()?);
                }
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                    self.bump();
                } else {
                    break;
                }
            }
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Gt)) {
                self.bump();
            }
            Ok(Type::Generic { name, args })
        } else {
            Ok(match name.as_str() {
                "Int" => Type::Int,
                "Bool" => Type::Bool,
                _ => Type::Named(name),
            })
        }
    }

    fn parse_expr_stopping_before_block(
        &mut self,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        self.parse_expr_in_ctx("<law>", guarded_vars)
    }

    fn parse_expr_in_ctx(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        self.parse_pratt(0, fn_name, guarded_vars)
    }

    fn infix_bp(kind: &UnifiedTokKind) -> Option<(u8, u8)> {
        Some(match kind {
            UnifiedTokKind::PipePipe => (3, 4),
            UnifiedTokKind::AmpAmp => (5, 6),
            UnifiedTokKind::EqEq | UnifiedTokKind::BangEq => (7, 8),
            UnifiedTokKind::Lt | UnifiedTokKind::Le | UnifiedTokKind::Gt | UnifiedTokKind::Ge => (9, 10),
            UnifiedTokKind::PipeGt => (11, 12),
            UnifiedTokKind::QuestionQuestion => (14, 13),
            UnifiedTokKind::Plus | UnifiedTokKind::Minus => (17, 18),
            UnifiedTokKind::Star | UnifiedTokKind::Slash | UnifiedTokKind::Percent => (19, 20),
            UnifiedTokKind::Caret => (23, 22),
            _ => return None,
        })
    }

    fn parse_pratt(
        &mut self,
        min_bp: u8,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        let mut lhs = self.parse_unary_or_postfix(fn_name, guarded_vars)?;

        loop {
            let op_kind = match self.peek().map(|t| &t.kind) {
                Some(k) => k.clone(),
                None => break,
            };
            let Some((l_bp, r_bp)) = Self::infix_bp(&op_kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }

            // Level 5: 链式数学不等式 ANF 单次求值降级 (`0 < f(x) <= limit`)
            if matches!(
                op_kind,
                UnifiedTokKind::Lt | UnifiedTokKind::Le | UnifiedTokKind::Gt | UnifiedTokKind::Ge
            ) {
                let mut operands = vec![lhs];
                let mut ops = Vec::new();
                while let Some(cmp_tok) = self.peek().map(|t| t.kind.clone())
                    && matches!(
                        cmp_tok,
                        UnifiedTokKind::Lt
                            | UnifiedTokKind::Le
                            | UnifiedTokKind::Gt
                            | UnifiedTokKind::Ge
                    )
                {
                    self.bump();
                    ops.push(tok_to_cmp_binop(&cmp_tok));
                    operands.push(self.parse_pratt(10, fn_name, guarded_vars)?);
                }

                if ops.len() == 1 {
                    lhs = Expr::BinOp {
                        op: ops[0],
                        lhs: Box::new(operands.remove(0)),
                        rhs: Box::new(operands.remove(0)),
                    };
                } else {
                    self.chained_comparisons_lowered += 1;
                    lhs = self.desugar_chained_inequality_anf(operands, ops);
                }
                continue;
            }

            // Level 6: Pipe `lhs |> rhs`（含 1 级 `_` 占位符闭包提升）
            if op_kind == UnifiedTokKind::PipeGt {
                self.bump();
                let sp = self.current_span();
                let rhs = self.parse_pratt(r_bp, fn_name, guarded_vars)?;
                lhs = self.lower_pipe_application(lhs, rhs, sp);
                continue;
            }

            let op_tok = self.bump().expect("infix op");
            let op_span = Span::new(op_tok.start, op_tok.end, op_tok.line, op_tok.col);
            let rhs = self.parse_pratt(r_bp, fn_name, guarded_vars)?;

            // FE-05 QF_NIA 非线性安全防线：变量与变量的乘除取模须明确守卫或 `round`/`decide`
            if matches!(op_kind, UnifiedTokKind::Star | UnifiedTokKind::Slash | UnifiedTokKind::Percent)
                && !is_const_or_linear_mul_div(&op_kind, &lhs, &rhs, guarded_vars)
            {
                return Err(vec![self.make_err(
                    "E-VER-NONLINEAR-UNPROVED",
                    op_span,
                    "unbounded nonlinear QF_NIA multiplication/division cannot be discharged automatically",
                    "bound both factors/divisor with explicit `when` guards, wrap with `round(...)`, or mark `decide(\"reason\")`",
                )]);
            }

            if op_kind == UnifiedTokKind::Caret {
                if let Expr::IntLit(exp) = rhs
                    && (0..=16).contains(&exp)
                {
                    let mut acc = Expr::IntLit(1);
                    for _ in 0..exp {
                        acc = Expr::BinOp {
                            op: BinOp::CheckedMul,
                            lhs: Box::new(acc),
                            rhs: Box::new(lhs.clone()),
                        };
                    }
                    lhs = acc;
                    continue;
                }
                lhs = Expr::BinOp {
                    op: BinOp::CheckedMul,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                };
                continue;
            }

            if op_kind == UnifiedTokKind::QuestionQuestion {
                lhs = Expr::Call {
                    name: "__coalesce".to_string(),
                    args: vec![lhs, rhs],
                };
                continue;
            }

            let bin = match op_kind {
                UnifiedTokKind::Plus => BinOp::CheckedAdd,
                UnifiedTokKind::Minus => BinOp::CheckedSub,
                UnifiedTokKind::Star => BinOp::CheckedMul,
                UnifiedTokKind::Slash => BinOp::CheckedDiv,
                UnifiedTokKind::Percent => BinOp::CheckedMod,
                UnifiedTokKind::EqEq => BinOp::Eq,
                UnifiedTokKind::BangEq => BinOp::Ne,
                UnifiedTokKind::AmpAmp => BinOp::And,
                UnifiedTokKind::PipePipe => BinOp::Or,
                _ => unreachable!(),
            };
            lhs = Expr::BinOp {
                op: bin,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }

        Ok(lhs)
    }

    fn desugar_chained_inequality_anf(&mut self, operands: Vec<Expr>, ops: Vec<BinOp>) -> Expr {
        // 用不可变 SSA 临时绑定保障中间操作数至多求值一次，且遵循短路顺序
        let sp = self.current_span();
        let mut stmts = Vec::new();
        let mut temps = Vec::with_capacity(operands.len());
        for op_expr in operands {
            match op_expr {
                e @ (Expr::IntLit(_) | Expr::BoolLit(_) | Expr::Var(_)) => temps.push(e),
                complex => {
                    let tname = self.fresh_temp("cmp");
                    stmts.push(Stmt::Let {
                        name: tname.clone(),
                        ty: Some(Type::Int),
                        value: complex,
                        span: sp,
                    });
                    temps.push(Expr::Var(tname));
                }
            }
        }
        let mut cond = Expr::BinOp {
            op: ops[0],
            lhs: Box::new(temps[0].clone()),
            rhs: Box::new(temps[1].clone()),
        };
        for i in 1..ops.len() {
            let next_cmp = Expr::BinOp {
                op: ops[i],
                lhs: Box::new(temps[i].clone()),
                rhs: Box::new(temps[i + 1].clone()),
            };
            cond = Expr::BinOp {
                op: BinOp::And,
                lhs: Box::new(cond),
                rhs: Box::new(next_cmp),
            };
        }
        if stmts.is_empty() {
            cond
        } else {
            Expr::Block(Block {
                stmts,
                tail: Some(Box::new(cond)),
                span: sp,
            })
        }
    }

    fn lower_pipe_application(&mut self, lhs: Expr, rhs: Expr, sp: Span) -> Expr {
        let pipe_var = self.fresh_temp("pipe");
        let pipe_let = Stmt::Let {
            name: pipe_var.clone(),
            ty: None,
            value: lhs,
            span: sp,
        };
        let applied = match rhs {
            Expr::Call { name, mut args } => {
                let mut replaced_placeholder = false;
                for arg in &mut args {
                    if matches!(arg, Expr::Var(v) if v == "__placeholder_0") {
                        *arg = Expr::Var(pipe_var.clone());
                        replaced_placeholder = true;
                        self.placeholder_lambdas_lowered += 1;
                    } else if replace_placeholder_top_level(arg, &pipe_var) {
                        replaced_placeholder = true;
                        self.placeholder_lambdas_lowered += 1;
                    }
                }
                if !replaced_placeholder {
                    args.insert(0, Expr::Var(pipe_var));
                }
                Expr::Call { name, args }
            }
            Expr::Var(fn_target) => Expr::Call {
                name: fn_target,
                args: vec![Expr::Var(pipe_var)],
            },
            other => Expr::Call {
                name: "__pipe_apply".to_string(),
                args: vec![Expr::Var(pipe_var), other],
            },
        };
        Expr::Block(Block {
            stmts: vec![pipe_let],
            tail: Some(Box::new(applied)),
            span: sp,
        })
    }

    fn parse_unary_or_postfix(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        match self.peek().map(|t| &t.kind) {
            Some(UnifiedTokKind::Bang) => {
                self.bump();
                let inner = self.parse_pratt(21, fn_name, guarded_vars)?;
                Ok(Expr::UnaryNot(Box::new(inner)))
            }
            Some(UnifiedTokKind::Minus) => {
                self.bump();
                let inner = self.parse_pratt(21, fn_name, guarded_vars)?;
                if let Expr::IntLit(v) = inner {
                    Ok(Expr::IntLit(-v))
                } else {
                    Ok(Expr::UnaryNeg(Box::new(inner)))
                }
            }
            _ => self.parse_postfix(fn_name, guarded_vars),
        }
    }

    fn parse_postfix(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        let mut expr = self.parse_primary(fn_name, guarded_vars)?;

        loop {
            match self.peek().map(|t| &t.kind) {
                Some(UnifiedTokKind::Dot) => {
                    self.bump();
                    let sp = self.current_span();
                    let member = match self.bump() {
                        Some(UnifiedToken { kind: UnifiedTokKind::LowerIdent(f), .. }) => f,
                        Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(v), .. }) => {
                            if let Expr::Var(enum_name) = &expr {
                                expr = Expr::EnumVariant {
                                    enum_name: enum_name.clone(),
                                    variant: v,
                                };
                                continue;
                            } else {
                                return Err(vec![self.make_err(
                                    "E-SYN-UNEXPECTED-TOKEN",
                                    sp,
                                    "expected lowercase field or method name after `.`",
                                    "fields and methods use lowercase snake_case; variants follow `EnumName.Variant`",
                                )]);
                            }
                        }
                        _ => {
                            return Err(vec![self.make_err(
                                "E-SYN-UNEXPECTED-TOKEN",
                                sp,
                                "expected field/variant name after `.`",
                                "provide member name after `.`",
                            )]);
                        }
                    };

                    if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LParen)) {
                        let args = self.parse_arg_exprs(fn_name, guarded_vars)?;
                        if let Expr::Var(port_name) = &expr
                            && self.effects.iter().any(|e| e.name == *port_name)
                        {
                            // FE-05 Port bit-width overflow check
                            for (idx, a) in args.iter().enumerate() {
                                if let Some(limit) = self.port_ops_arg_bounds.get(&(port_name.clone(), member.clone(), idx))
                                    && let Some(val) = eval_const_i128(a)
                                    && !limit.contains(val)
                                {
                                    return Err(vec![self.make_err(
                                        "E-RANGE-PORT-OVERFLOW",
                                        sp,
                                        format!(
                                            "argument {idx} value {val} exceeds `{port_name}.{member}` boundary range [{}..={}]",
                                            limit.lo, limit.hi
                                        ),
                                        "narrow caller range via `always`/`when` guard or widen the declared `port` contract",
                                    )]);
                                }
                            }
                            if self.bound_ops.contains(&(port_name.clone(), member.clone())) {
                                expr = Expr::Call {
                                    name: format!("__bind_{port_name}_{member}"),
                                    args,
                                };
                            } else {
                                expr = Expr::Perform {
                                    effect_name: port_name.clone(),
                                    op: member,
                                    args,
                                };
                            }
                            continue;
                        }
                        let mut method_args = Vec::with_capacity(args.len() + 1);
                        method_args.push(expr);
                        method_args.extend(args);
                        expr = Expr::Call {
                            name: member,
                            args: method_args,
                        };
                    } else {
                        expr = Expr::FieldAccess {
                            target: Box::new(expr),
                            field: member,
                        };
                    }
                }
                Some(UnifiedTokKind::LParen) => {
                    // FE-01: 具名实体括号构造 `Vault(buyer: 100, seller: 0)` vs 普通函数调用 `foo(1, 2)`
                    if let Expr::Var(target_name) = &expr {
                        if target_name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                            let fields = self.parse_named_or_pos_record_ctor(target_name, fn_name, guarded_vars)?;
                            expr = Expr::RecordLit {
                                type_name: target_name.clone(),
                                fields,
                            };
                            continue;
                        }
                        let args = self.parse_arg_exprs(fn_name, guarded_vars)?;
                        if target_name == "round" {
                            // `round(expr)` 作为线性安全边界转换
                            expr = args.into_iter().next().unwrap_or(Expr::IntLit(0));
                            continue;
                        }
                        expr = Expr::Call {
                            name: target_name.clone(),
                            args,
                        };
                    } else {
                        let args = self.parse_arg_exprs(fn_name, guarded_vars)?;
                        expr = Expr::Call {
                            name: "__invoke".to_string(),
                            args,
                        };
                    }
                }
                Some(UnifiedTokKind::LBrace) => {
                    // FE-01 硬阻断：若对 `UpperIdent` 后紧跟 `{ ... }`，拒绝并提示括号构造！
                    if let Expr::Var(type_name) = &expr
                        && type_name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    {
                        let sp = self.current_span();
                        return Err(vec![self.make_err(
                            "E-SYN-CTOR-REQUIRES-PARENS",
                            sp,
                            format!("entity construction `{type_name} {{ ... }}` violates FE-01 block orthogonality"),
                            format!("use parentheses for named construction: `{type_name}(field: value, ...)`"),
                        )]);
                    }
                    break;
                }
                _ => break,
            }
        }

        Ok(expr)
    }

    fn parse_named_or_pos_record_ctor(
        &mut self,
        type_name: &str,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Vec<(String, Expr)>, Vec<UnifiedDiagnostic>> {
        self.bump(); // `(`
        let mut fields = Vec::new();
        let schema_fields = self.record_fields.get(type_name).cloned().unwrap_or_default();
        let mut pos_idx = 0usize;

        while !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen | UnifiedTokKind::Eof) | None) {
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LowerIdent(_)))
                && matches!(self.peek_at(1).map(|t| &t.kind), Some(UnifiedTokKind::Colon))
            {
                let fname = match self.bump() {
                    Some(UnifiedToken { kind: UnifiedTokKind::LowerIdent(s), .. }) => s,
                    _ => unreachable!(),
                };
                self.bump(); // `:`
                let val = self.parse_expr_in_ctx(fn_name, guarded_vars)?;
                fields.push((fname, val));
            } else {
                let val = self.parse_expr_in_ctx(fn_name, guarded_vars)?;
                let fname = schema_fields
                    .get(pos_idx)
                    .cloned()
                    .unwrap_or_else(|| format!("f{pos_idx}"));
                fields.push((fname, val));
            }
            pos_idx += 1;
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                self.bump();
            } else {
                break;
            }
        }
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
            self.bump();
        }
        Ok(fields)
    }

    fn parse_arg_exprs(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Vec<Expr>, Vec<UnifiedDiagnostic>> {
        self.bump(); // `(`
        let mut args = Vec::new();
        while !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen | UnifiedTokKind::Eof) | None) {
            args.push(self.parse_expr_in_ctx(fn_name, guarded_vars)?);
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                self.bump();
            } else {
                break;
            }
        }
        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
            self.bump();
        }
        Ok(args)
    }

    fn parse_primary(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        match self.peek().map(|t| t.kind.clone()) {
            Some(UnifiedTokKind::IntLit(v)) => {
                self.bump();
                Ok(Expr::IntLit(v))
            }
            Some(UnifiedTokKind::DecLit(raw)) => {
                self.bump();
                let (mantissa, scale) = parse_decimal_parts(&raw);
                Ok(Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                })
            }
            Some(UnifiedTokKind::DurationLit(v, unit)) => {
                self.bump();
                let millis = match unit.as_str() {
                    "ns" => i128::from(v) / 1_000_000,
                    "us" => i128::from(v) / 1_000,
                    "ms" => i128::from(v),
                    "s" => i128::from(v) * 1_000,
                    "m" => i128::from(v) * 60_000,
                    "h" => i128::from(v) * 3_600_000,
                    _ => i128::from(v),
                };
                Ok(Expr::DurationLit {
                    raw: format!("{v}{unit}"),
                    millis,
                })
            }
            Some(UnifiedTokKind::UnitLit { amount, unit, .. }) => {
                let _ = (&self.unit_names, &self.expr_units);
                self.bump();
                self.expr_units.push(unit);
                let val = amount.parse::<i128>().unwrap_or(0);
                Ok(Expr::IntLit(val))
            }
            Some(UnifiedTokKind::Keyword(OmegaKeyword::True)) => {
                self.bump();
                Ok(Expr::BoolLit(true))
            }
            Some(UnifiedTokKind::Keyword(OmegaKeyword::False)) => {
                self.bump();
                Ok(Expr::BoolLit(false))
            }
            Some(UnifiedTokKind::StrLit(s)) => {
                self.bump();
                Ok(Expr::StrLit(s))
            }
            Some(UnifiedTokKind::StrStart(head)) => {
                self.bump();
                let mut acc = Expr::StrLit(head);
                loop {
                    let interp_expr = self.parse_expr_in_ctx(fn_name, guarded_vars)?;
                    acc = Expr::Call {
                        name: "__concat".to_string(),
                        args: vec![acc, interp_expr],
                    };
                    match self.bump() {
                        Some(UnifiedToken { kind: UnifiedTokKind::StrMid(seg), .. }) => {
                            acc = Expr::Call {
                                name: "__concat".to_string(),
                                args: vec![acc, Expr::StrLit(seg)],
                            };
                        }
                        Some(UnifiedToken { kind: UnifiedTokKind::StrEnd(tail), .. }) => {
                            if !tail.is_empty() {
                                acc = Expr::Call {
                                    name: "__concat".to_string(),
                                    args: vec![acc, Expr::StrLit(tail)],
                                };
                            }
                            break;
                        }
                        _ => break,
                    }
                }
                Ok(acc)
            }
            Some(UnifiedTokKind::LowerIdent(name)) => {
                self.bump();
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Lt))
                    && self.lookahead_is_type_args()
                {
                    let _type_args = self.parse_type_params()?;
                }
                Ok(Expr::Var(name))
            }
            Some(UnifiedTokKind::UpperIdent(name)) => {
                self.bump();
                if let Some(enum_name) = self.enum_variants.get(&name).cloned()
                    && !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Dot | UnifiedTokKind::LParen | UnifiedTokKind::LBrace))
                {
                    return Ok(Expr::EnumVariant {
                        enum_name,
                        variant: name,
                    });
                }
                Ok(Expr::Var(name))
            }
            Some(UnifiedTokKind::Underscore) => {
                self.bump();
                Ok(Expr::Var("__placeholder_0".to_string()))
            }
            Some(UnifiedTokKind::Keyword(OmegaKeyword::When)) => self.parse_when_expr(fn_name, guarded_vars),
            Some(UnifiedTokKind::Keyword(OmegaKeyword::Match)) => self.parse_match_expr(fn_name, guarded_vars),
            Some(UnifiedTokKind::Keyword(OmegaKeyword::Decide)) => {
                let d_tok = self.bump().expect("decide");
                let mut reason = "unresolved_decision".to_string();
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LParen)) {
                    self.bump();
                    if let Some(UnifiedToken { kind: UnifiedTokKind::StrLit(s), .. }) = self.peek().cloned() {
                        self.bump();
                        reason = s;
                    }
                    if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                        self.bump();
                    }
                } else if let Some(UnifiedToken { kind: UnifiedTokKind::StrLit(s), .. }) = self.peek().cloned() {
                    self.bump();
                    reason = s;
                }
                self.decide_holes.push(UnifiedDecideHole {
                    line: d_tok.line,
                    col: d_tok.col,
                    enclosing_symbol: fn_name.to_string(),
                    reason,
                });
                Ok(Expr::IntLit(0))
            }
            Some(UnifiedTokKind::LParen) => {
                self.bump();
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                    self.bump();
                    return Ok(Expr::IntLit(0));
                }
                let inner = self.parse_expr_in_ctx(fn_name, guarded_vars)?;
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                    let mut elems = vec![inner];
                    while matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                        self.bump();
                        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                            break;
                        }
                        elems.push(self.parse_expr_in_ctx(fn_name, guarded_vars)?);
                    }
                    if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                        self.bump();
                    }
                    return Ok(Expr::Call {
                        name: "__tuple".to_string(),
                        args: elems,
                    });
                }
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RParen)) {
                    self.bump();
                }
                Ok(inner)
            }
            Some(UnifiedTokKind::LBracket) => {
                self.bump();
                let mut elems = Vec::new();
                while !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RBracket | UnifiedTokKind::Eof) | None) {
                    elems.push(self.parse_expr_in_ctx(fn_name, guarded_vars)?);
                    if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::RBracket)) {
                    self.bump();
                }
                Ok(Expr::Call {
                    name: "__vec".to_string(),
                    args: elems,
                })
            }
            Some(UnifiedTokKind::LBrace) => {
                let block = self.parse_block_body(true, &BTreeSet::new(), &BTreeSet::new(), false, fn_name)?;
                Ok(Expr::Block(block))
            }
            _ => Err(vec![self.make_err(
                "E-SYN-UNEXPECTED-TOKEN",
                sp,
                "unexpected token in expression",
                "check syntax near reported token",
            )]),
        }
    }

    fn lookahead_is_type_args(&self) -> bool {
        matches!(self.peek_at(1).map(|t| &t.kind), Some(UnifiedTokKind::UpperIdent(_)))
    }

    fn parse_when_expr(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        self.bump(); // `when`
        let cond = self.parse_expr_in_ctx(fn_name, guarded_vars)?;
        let mut then_guarded = guarded_vars.clone();
        collect_positive_guarded_vars(&cond, &mut then_guarded);

        let then_expr = self.parse_branch_body(fn_name, &then_guarded)?;
        self.skip_newlines();

        let else_expr = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Keyword(OmegaKeyword::Else))) {
            self.bump();
            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Keyword(OmegaKeyword::When))) {
                self.parse_when_expr(fn_name, guarded_vars)?
            } else {
                self.parse_branch_body(fn_name, guarded_vars)?
            }
        } else {
            Expr::IntLit(0)
        };

        Ok(Expr::If {
            cond: Box::new(cond),
            then_expr: Box::new(then_expr),
            else_expr: Box::new(else_expr),
        })
    }

    fn parse_branch_body(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        match self.peek().map(|t| &t.kind) {
            Some(UnifiedTokKind::LBrace) => {
                let blk = self.parse_block_body(true, &BTreeSet::new(), &BTreeSet::new(), false, fn_name)?;
                Ok(unwrap_single_tail_block(blk))
            }
            Some(UnifiedTokKind::Colon) => {
                self.bump();
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Newline)) {
                    self.bump();
                    if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Indent)) {
                        let blk = self.parse_block_body(false, &BTreeSet::new(), &BTreeSet::new(), false, fn_name)?;
                        return Ok(unwrap_single_tail_block(blk));
                    }
                }
                self.parse_expr_in_ctx(fn_name, guarded_vars)
            }
            _ => self.parse_expr_in_ctx(fn_name, guarded_vars),
        }
    }

    fn parse_match_expr(
        &mut self,
        fn_name: &str,
        guarded_vars: &BTreeSet<String>,
    ) -> Result<Expr, Vec<UnifiedDiagnostic>> {
        let sp = self.current_span();
        self.bump(); // `match`
        let scrutinee = self.parse_expr_stopping_before_block(guarded_vars)?;
        let uses_brace = self.consume_block_opener()?;

        struct ParsedArm {
            variants: Vec<(Option<String>, String)>,
            is_wildcard: bool,
            guard: Option<Expr>,
            body: Expr,
            span: Span,
        }

        let mut arms_raw = Vec::new();
        while !self.at_block_end(uses_brace) {
            self.skip_newlines();
            if self.at_block_end(uses_brace) {
                break;
            }
            let a_span = self.current_span();
            let mut variants = Vec::new();
            let mut is_wildcard = false;

            loop {
                match self.bump() {
                    Some(UnifiedToken { kind: UnifiedTokKind::Underscore, .. }) => {
                        is_wildcard = true;
                    }
                    Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(first), .. }) => {
                        if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Dot)) {
                            self.bump();
                            if let Some(UnifiedToken { kind: UnifiedTokKind::UpperIdent(var), .. }) = self.bump() {
                                variants.push((Some(first), var));
                            }
                        } else {
                            let inferred_enum = self.enum_variants.get(&first).cloned();
                            variants.push((inferred_enum, first));
                        }
                    }
                    _ => {}
                }
                if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Pipe)) {
                    self.bump();
                } else {
                    break;
                }
            }

            let guard = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Keyword(OmegaKeyword::When))) {
                self.bump();
                Some(self.parse_expr_in_ctx(fn_name, guarded_vars)?)
            } else {
                None
            };

            if !matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::FatArrow)) {
                return Err(vec![self.make_err(
                    "E-SYN-UNEXPECTED-TOKEN",
                    a_span,
                    "expected `=>` after match pattern",
                    "write match arms as `Variant => result` or `_ => fallback`",
                )]);
            }
            self.bump(); // `=>`
            let body = if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::LBrace)) {
                unwrap_single_tail_block(
                    self.parse_block_body(true, &BTreeSet::new(), &BTreeSet::new(), false, fn_name)?,
                )
            } else {
                self.parse_expr_in_ctx(fn_name, guarded_vars)?
            };

            if matches!(self.peek().map(|t| &t.kind), Some(UnifiedTokKind::Comma)) {
                self.bump();
            }
            arms_raw.push(ParsedArm {
                variants,
                is_wildcard,
                guard,
                body,
                span: a_span,
            });
            self.skip_newlines();
        }
        self.consume_block_closer(uses_brace)?;

        // 判断目标枚举类型（从显式枚举前缀或唯一单枚举匹配）
        let mut target_enum: Option<String> = None;
        for arm in &arms_raw {
            for (e_opt, _) in &arm.variants {
                if let Some(e) = e_opt {
                    target_enum = Some(e.clone());
                    break;
                }
            }
            if target_enum.is_some() {
                break;
            }
        }

        let has_guards = arms_raw.iter().any(|a| a.guard.is_some());
        if !has_guards && let Some(ref enum_name) = target_enum {
            let mut covered = BTreeSet::new();
            let mut lowered_arms = Vec::new();
            for arm in arms_raw {
                if arm.is_wildcard {
                    if let Some(decl) = self.enums.iter().find(|e| e.name == *enum_name) {
                        for v in &decl.variants {
                            if covered.insert(v.clone()) {
                                lowered_arms.push(MatchArm {
                                    enum_name: enum_name.clone(),
                                    variant: v.clone(),
                                    body: arm.body.clone(),
                                    span: arm.span,
                                });
                            }
                        }
                    }
                } else {
                    for (_, var) in arm.variants {
                        if covered.insert(var.clone()) {
                            lowered_arms.push(MatchArm {
                                enum_name: enum_name.clone(),
                                variant: var,
                                body: arm.body.clone(),
                                span: arm.span,
                            });
                        }
                    }
                }
            }
            return Ok(Expr::Match {
                scrutinee: Box::new(scrutinee),
                arms: lowered_arms,
            });
        }

        // 若包含 `when` 守卫或泛用值匹配，折叠为嵌套安全 `Expr::If`
        let scrut_tmp = self.fresh_temp("match");
        let mut acc = Expr::IntLit(0);
        for arm in arms_raw.into_iter().rev() {
            if arm.is_wildcard && arm.guard.is_none() {
                acc = arm.body;
            } else {
                let mut cond_parts = Vec::new();
                for (e_opt, var) in &arm.variants {
                    let enum_nm = e_opt
                        .clone()
                        .or_else(|| target_enum.clone())
                        .unwrap_or_default();
                    cond_parts.push(Expr::BinOp {
                        op: BinOp::Eq,
                        lhs: Box::new(Expr::Var(scrut_tmp.clone())),
                        rhs: Box::new(Expr::EnumVariant {
                            enum_name: enum_nm,
                            variant: var.clone(),
                        }),
                    });
                }
                let mut arm_cond = if cond_parts.is_empty() {
                    Expr::BoolLit(true)
                } else {
                    cond_parts
                        .into_iter()
                        .reduce(|a, b| Expr::BinOp {
                            op: BinOp::Or,
                            lhs: Box::new(a),
                            rhs: Box::new(b),
                        })
                        .unwrap()
                };
                if let Some(g) = arm.guard {
                    arm_cond = Expr::BinOp {
                        op: BinOp::And,
                        lhs: Box::new(arm_cond),
                        rhs: Box::new(g),
                    };
                }
                acc = Expr::If {
                    cond: Box::new(arm_cond),
                    then_expr: Box::new(arm.body),
                    else_expr: Box::new(acc),
                };
            }
        }
        Ok(Expr::Block(Block {
            stmts: vec![Stmt::Let {
                name: scrut_tmp,
                ty: None,
                value: scrutinee,
                span: sp,
            }],
            tail: Some(Box::new(acc)),
            span: sp,
        }))
    }

    fn infer_and_propagate_signatures(&mut self) -> Result<(), Vec<UnifiedDiagnostic>> {
        // 1. 构建调用图并传播 Port 效应集合（彻底消灭内部 rules 的 `with Port` 样板）
        let mut fn_sigs = BTreeMap::new();
        for f in &self.functions {
            let mut effects = f.effects.clone();
            let mut calls_out = Vec::new();
            collect_block_effects_and_calls(&f.body, &mut effects, &mut calls_out);
            fn_sigs.insert(
                f.name.clone(),
                FnSigInfo {
                    param_types: f
                        .params
                        .iter()
                        .map(|p| {
                            if p.ty == Type::Named("_Inferred".to_string()) {
                                None
                            } else {
                                Some(p.ty.clone())
                            }
                        })
                        .collect(),
                    effects,
                    calls_out,
                },
            );
        }

        // 不动点传递效应闭合
        let mut changed = true;
        while changed {
            changed = false;
            let snapshot: BTreeMap<String, BTreeSet<String>> = fn_sigs
                .iter()
                .map(|(k, v)| (k.clone(), v.effects.clone()))
                .collect();
            for info in fn_sigs.values_mut() {
                for callee in &info.calls_out {
                    if let Some(c_effs) = snapshot.get(callee) {
                        for e in c_effs {
                            if info.effects.insert(e.clone()) {
                                changed = true;
                            }
                        }
                    }
                }
            }
        }

        // 2. 双向推导：从调用点实参类型 + 函数体操作特征推断未标注参数类型
        let mut inferred_param_types: BTreeMap<String, Vec<Option<Type>>> = BTreeMap::new();
        for f in &self.functions {
            let mut pts: Vec<Option<Type>> = fn_sigs
                .get(&f.name)
                .map(|s| s.param_types.clone())
                .unwrap_or_default();
            for (idx, param) in f.params.iter().enumerate() {
                if pts.get(idx).and_then(|o| o.as_ref()).is_none() {
                    if let Some(body_ty) = infer_param_type_from_block(&param.name, &f.body, &self.enum_variants) {
                        if let Some(slot) = pts.get_mut(idx) {
                            *slot = Some(body_ty);
                        }
                    }
                }
            }
            inferred_param_types.insert(f.name.clone(), pts);
        }

        // 从调用实参补充未定型参数（如 `choose(true, "go")`）
        let known_fn_bodies: Vec<Block> = self.functions.iter().map(|f| f.body.clone()).collect();
        for blk in &known_fn_bodies {
            propagate_call_arg_types_from_block(blk, &mut inferred_param_types, &self.enum_variants);
        }

        // 3. 回填并记录 LSP X-Ray Inlay Hints
        for f in &mut self.functions {
            if let Some(info) = fn_sigs.get(&f.name) {
                f.effects = info.effects.clone();
            }
            if let Some(pts) = inferred_param_types.get(&f.name) {
                for (p, inferred_opt) in f.params.iter_mut().zip(pts.iter()) {
                    if p.ty == Type::Named("_Inferred".to_string()) {
                        let resolved = inferred_opt.clone().unwrap_or(Type::Int);
                        self.inlay_annotations.push(UnifiedInlayAnnotation {
                            line: p.span.line,
                            col: p.span.col + p.name.len(),
                            label: format!(": {}", resolved.to_gift_string()),
                            tooltip: format!("Inferred parameter type `{}` for `{}`", resolved.to_gift_string(), f.name),
                        });
                        p.ty = resolved;
                    }
                }
            }
            if f.ret_ty == Type::Named("_Inferred".to_string()) {
                let resolved_ret = infer_block_return_ty(&f.body, &f.params, &inferred_param_types);
                self.inlay_annotations.push(UnifiedInlayAnnotation {
                    line: f.span.line,
                    col: f.span.col + f.name.len(),
                    label: format!("-> {}", resolved_ret.to_gift_string()),
                    tooltip: format!("Inferred return type `{}` for `{}`", resolved_ret.to_gift_string(), f.name),
                });
                f.ret_ty = resolved_ret;
            }
        }
        self.fn_signatures = fn_sigs;
        Ok(())
    }
}

fn check_no_poly_recursion(
    fn_name: &str,
    type_params: &[String],
    body: &Block,
    span: Span,
    lowerer: &DirectLowerer,
) -> Result<(), Vec<UnifiedDiagnostic>> {
    if type_params.is_empty() {
        return Ok(());
    }
    let mut calls = Vec::new();
    let mut effs = BTreeSet::new();
    collect_block_effects_and_calls(body, &mut effs, &mut calls);
    // 检测带复合扩展的自递归调用模式
    if calls.iter().any(|c| c == fn_name) && expr_contains_nested_generic_self_call(body, fn_name) {
        return Err(vec![lowerer.make_err(
            "E-TYP-POLY-RECURSION",
            span,
            format!("polymorphic recursion detected in generic rule `{fn_name}`"),
            "keep recursive calls at identical type instantiations or split into non-generic helper",
        )]);
    }
    Ok(())
}

fn expr_contains_nested_generic_self_call(blk: &Block, fn_name: &str) -> bool {
    let mut found = false;
    for s in &blk.stmts {
        let e = match s {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Assign { value, .. } | Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => value,
            Stmt::For { body, .. } => {
                if expr_contains_nested_generic_self_call(body, fn_name) {
                    return true;
                }
                continue;
            }
        };
        if expr_calls_self_nested(e, fn_name) {
            found = true;
        }
    }
    if let Some(t) = &blk.tail
        && expr_calls_self_nested(t, fn_name)
    {
        found = true;
    }
    found
}

fn expr_calls_self_nested(e: &Expr, fn_name: &str) -> bool {
    match e {
        Expr::Call { name, args } => {
            if name == fn_name && args.iter().any(|a| matches!(a, Expr::Call { name: c, .. } if c == "__tuple" || c == "__vec")) {
                return true;
            }
            args.iter().any(|a| expr_calls_self_nested(a, fn_name))
        }
        Expr::BinOp { lhs, rhs, .. } => expr_calls_self_nested(lhs, fn_name) || expr_calls_self_nested(rhs, fn_name),
        Expr::If { cond, then_expr, else_expr } => {
            expr_calls_self_nested(cond, fn_name)
                || expr_calls_self_nested(then_expr, fn_name)
                || expr_calls_self_nested(else_expr, fn_name)
        }
        Expr::Block(b) => expr_contains_nested_generic_self_call(b, fn_name),
        _ => false,
    }
}

fn unwrap_single_tail_block(b: Block) -> Expr {
    if b.stmts.is_empty()
        && let Some(t) = b.tail
    {
        *t
    } else {
        Expr::Block(b)
    }
}

fn replace_placeholder_top_level(expr: &mut Expr, replacement: &str) -> bool {
    match expr {
        Expr::Var(v) if v == "__placeholder_0" => {
            *v = replacement.to_string();
            true
        }
        Expr::BinOp { lhs, rhs, .. } => {
            let l = replace_placeholder_top_level(lhs, replacement);
            let r = replace_placeholder_top_level(rhs, replacement);
            l || r
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            replace_placeholder_top_level(inner, replacement)
        }
        Expr::FieldAccess { target, .. } => replace_placeholder_top_level(target, replacement),
        // FE-02/Unit 7 铁律：1 级 `_` 占位符严禁穿透内嵌函数调用边界！
        Expr::Call { .. } => false,
        _ => false,
    }
}

fn tok_to_cmp_binop(k: &UnifiedTokKind) -> BinOp {
    match k {
        UnifiedTokKind::Lt => BinOp::Lt,
        UnifiedTokKind::Le => BinOp::Le,
        UnifiedTokKind::Gt => BinOp::Gt,
        UnifiedTokKind::Ge => BinOp::Ge,
        _ => unreachable!(),
    }
}

fn is_const_or_linear_mul_div(
    op: &UnifiedTokKind,
    lhs: &Expr,
    rhs: &Expr,
    guarded_vars: &BTreeSet<String>,
) -> bool {
    if matches!(op, UnifiedTokKind::Star) {
        if matches!(lhs, Expr::IntLit(_)) || matches!(rhs, Expr::IntLit(_)) {
            return true;
        }
        // 变量 * 变量（QF_NIA）需双方受前置守卫或 round/decide
        let l_guarded = matches!(lhs, Expr::Var(v) if guarded_vars.contains(v));
        let r_guarded = matches!(rhs, Expr::Var(v) if guarded_vars.contains(v));
        return l_guarded && r_guarded;
    }
    // Slash / Percent：除数若是常量非零或受正整数守卫则线性/安全放行
    if let Expr::IntLit(d) = rhs {
        return *d != 0;
    }
    matches!(rhs, Expr::Var(v) if guarded_vars.contains(v))
}

fn collect_positive_guarded_vars(cond: &Expr, guarded: &mut BTreeSet<String>) {
    match cond {
        Expr::BinOp { op: BinOp::And, lhs, rhs } => {
            collect_positive_guarded_vars(lhs, guarded);
            collect_positive_guarded_vars(rhs, guarded);
        }
        Expr::BinOp { op: BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le | BinOp::Ne, lhs, rhs } => {
            if let Expr::Var(v) = lhs.as_ref() {
                guarded.insert(v.clone());
            }
            if let Expr::Var(v) = rhs.as_ref() {
                guarded.insert(v.clone());
            }
        }
        Expr::Block(b) => {
            if let Some(t) = &b.tail {
                collect_positive_guarded_vars(t, guarded);
            }
        }
        _ => {}
    }
}

fn collect_interval_constraints(expr: &Expr, intervals: &mut BTreeMap<String, ValueInterval>) {
    match expr {
        Expr::BinOp { op: BinOp::And, lhs, rhs } => {
            collect_interval_constraints(lhs, intervals);
            collect_interval_constraints(rhs, intervals);
        }
        Expr::Block(b) => {
            if let Some(t) = &b.tail {
                collect_interval_constraints(t, intervals);
            }
        }
        Expr::BinOp { op, lhs, rhs } => {
            match (lhs.as_ref(), rhs.as_ref()) {
                (Expr::Var(v), Expr::IntLit(c)) => {
                    let iv = match op {
                        BinOp::Ge => Some(ValueInterval::new(*c, i128::MAX)),
                        BinOp::Gt => Some(ValueInterval::new(c.saturating_add(1), i128::MAX)),
                        BinOp::Le => Some(ValueInterval::new(i128::MIN, *c)),
                        BinOp::Lt => Some(ValueInterval::new(i128::MIN, c.saturating_sub(1))),
                        BinOp::Eq => Some(ValueInterval::point(*c)),
                        _ => None,
                    };
                    if let Some(c_iv) = iv {
                        let e = intervals
                            .entry(v.clone())
                            .or_insert(ValueInterval::new(i128::MIN, i128::MAX));
                        *e = e.intersect(c_iv);
                    }
                }
                (Expr::IntLit(c), Expr::Var(v)) => {
                    let iv = match op {
                        BinOp::Le => Some(ValueInterval::new(*c, i128::MAX)),
                        BinOp::Lt => Some(ValueInterval::new(c.saturating_add(1), i128::MAX)),
                        BinOp::Ge => Some(ValueInterval::new(i128::MIN, *c)),
                        BinOp::Gt => Some(ValueInterval::new(i128::MIN, c.saturating_sub(1))),
                        BinOp::Eq => Some(ValueInterval::point(*c)),
                        _ => None,
                    };
                    if let Some(c_iv) = iv {
                        let e = intervals
                            .entry(v.clone())
                            .or_insert(ValueInterval::new(i128::MIN, i128::MAX));
                        *e = e.intersect(c_iv);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn collect_negated_interval_constraints(expr: &Expr, intervals: &mut BTreeMap<String, ValueInterval>) {
    if let Expr::BinOp { op, lhs, rhs } = expr
        && let (Expr::Var(v), Expr::IntLit(c)) = (lhs.as_ref(), rhs.as_ref())
    {
        let neg_op = match op {
            BinOp::Lt => Some(BinOp::Ge),
            BinOp::Le => Some(BinOp::Gt),
            BinOp::Gt => Some(BinOp::Le),
            BinOp::Ge => Some(BinOp::Lt),
            _ => None,
        };
        if let Some(nop) = neg_op {
            collect_interval_constraints(
                &Expr::BinOp {
                    op: nop,
                    lhs: Box::new(Expr::Var(v.clone())),
                    rhs: Box::new(Expr::IntLit(*c)),
                },
                intervals,
            );
        }
    }
}

fn eval_const_i128(e: &Expr) -> Option<i128> {
    match e {
        Expr::IntLit(n) => Some(*n),
        Expr::UnaryNeg(inner) => eval_const_i128(inner).and_then(|x| x.checked_neg()),
        Expr::BinOp { op, lhs, rhs } => {
            let l = eval_const_i128(lhs)?;
            let r = eval_const_i128(rhs)?;
            match op {
                BinOp::CheckedAdd | BinOp::Add => l.checked_add(r),
                BinOp::CheckedSub | BinOp::Sub => l.checked_sub(r),
                BinOp::CheckedMul | BinOp::Mul => l.checked_mul(r),
                BinOp::CheckedDiv => l.checked_div(r),
                _ => None,
            }
        }
        _ => None,
    }
}

fn parse_decimal_parts(raw: &str) -> (i128, u8) {
    if let Some((whole, frac)) = raw.split_once('.') {
        let joined = format!("{whole}{frac}");
        let m = joined.parse::<i128>().unwrap_or(0);
        let s = u8::try_from(frac.len()).unwrap_or(0);
        (m, s)
    } else {
        (raw.parse::<i128>().unwrap_or(0), 0)
    }
}

fn collect_block_effects_and_calls(
    blk: &Block,
    effects: &mut BTreeSet<String>,
    calls: &mut Vec<String>,
) {
    for st in &blk.stmts {
        match st {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. }
            | Stmt::Expr { expr: value, .. } => collect_expr_effects_and_calls(value, effects, calls),
            Stmt::For { start, end, body, .. } => {
                collect_expr_effects_and_calls(start, effects, calls);
                collect_expr_effects_and_calls(end, effects, calls);
                collect_block_effects_and_calls(body, effects, calls);
            }
        }
    }
    if let Some(t) = &blk.tail {
        collect_expr_effects_and_calls(t, effects, calls);
    }
}

fn collect_expr_effects_and_calls(
    e: &Expr,
    effects: &mut BTreeSet<String>,
    calls: &mut Vec<String>,
) {
    match e {
        Expr::Call { name, args } => {
            calls.push(name.clone());
            for a in args {
                collect_expr_effects_and_calls(a, effects, calls);
            }
        }
        Expr::Perform { effect_name, args, .. } => {
            effects.insert(effect_name.clone());
            for a in args {
                collect_expr_effects_and_calls(a, effects, calls);
            }
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_effects_and_calls(lhs, effects, calls);
            collect_expr_effects_and_calls(rhs, effects, calls);
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_expr_effects_and_calls(inner, effects, calls);
        }
        Expr::If { cond, then_expr, else_expr } => {
            collect_expr_effects_and_calls(cond, effects, calls);
            collect_expr_effects_and_calls(then_expr, effects, calls);
            collect_expr_effects_and_calls(else_expr, effects, calls);
        }
        Expr::Match { scrutinee, arms } => {
            collect_expr_effects_and_calls(scrutinee, effects, calls);
            for a in arms {
                collect_expr_effects_and_calls(&a.body, effects, calls);
            }
        }
        Expr::Block(b) => collect_block_effects_and_calls(b, effects, calls),
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                collect_expr_effects_and_calls(v, effects, calls);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_effects_and_calls(target, effects, calls),
        _ => {}
    }
}

fn infer_param_type_from_block(
    param: &str,
    blk: &Block,
    enum_variants: &BTreeMap<String, String>,
) -> Option<Type> {
    for s in &blk.stmts {
        let e = match s {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. }
            | Stmt::Expr { expr: value, .. } => value,
            Stmt::For { body, .. } => {
                if let Some(t) = infer_param_type_from_block(param, body, enum_variants) {
                    return Some(t);
                }
                continue;
            }
        };
        if let Some(t) = infer_param_type_from_expr(param, e, enum_variants) {
            return Some(t);
        }
    }
    blk.tail
        .as_ref()
        .and_then(|t| infer_param_type_from_expr(param, t, enum_variants))
}

fn infer_param_type_from_expr(
    param: &str,
    e: &Expr,
    enum_variants: &BTreeMap<String, String>,
) -> Option<Type> {
    match e {
        Expr::If { cond, then_expr, else_expr } => {
            if matches!(cond.as_ref(), Expr::Var(v) if v == param) {
                return Some(Type::Bool);
            }
            infer_param_type_from_expr(param, cond, enum_variants)
                .or_else(|| infer_param_type_from_expr(param, then_expr, enum_variants))
                .or_else(|| infer_param_type_from_expr(param, else_expr, enum_variants))
        }
        Expr::Match { scrutinee, arms } => {
            if matches!(scrutinee.as_ref(), Expr::Var(v) if v == param)
                && let Some(first) = arms.first()
                && !first.enum_name.is_empty()
            {
                return Some(Type::Named(first.enum_name.clone()));
            }
            infer_param_type_from_expr(param, scrutinee, enum_variants)
        }
        Expr::BinOp { op, lhs, rhs } => {
            if matches!(op, BinOp::And | BinOp::Or)
                && (matches!(lhs.as_ref(), Expr::Var(v) if v == param)
                    || matches!(rhs.as_ref(), Expr::Var(v) if v == param))
            {
                return Some(Type::Bool);
            }
            if matches!(op, BinOp::Eq | BinOp::Ne) {
                match (lhs.as_ref(), rhs.as_ref()) {
                    (Expr::Var(v), Expr::StrLit(_)) | (Expr::StrLit(_), Expr::Var(v)) if v == param => {
                        return Some(Type::Named("String".to_string()));
                    }
                    (Expr::Var(v), Expr::BoolLit(_)) | (Expr::BoolLit(_), Expr::Var(v)) if v == param => {
                        return Some(Type::Bool);
                    }
                    (Expr::Var(v), Expr::EnumVariant { enum_name, .. })
                    | (Expr::EnumVariant { enum_name, .. }, Expr::Var(v))
                        if v == param =>
                    {
                        return Some(Type::Named(enum_name.clone()));
                    }
                    _ => {}
                }
            }
            if matches!(
                op,
                BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::CheckedDiv
                    | BinOp::CheckedMod
                    | BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
            ) && (matches!(lhs.as_ref(), Expr::Var(v) if v == param)
                || matches!(rhs.as_ref(), Expr::Var(v) if v == param))
            {
                return Some(Type::Int);
            }
            infer_param_type_from_expr(param, lhs, enum_variants)
                .or_else(|| infer_param_type_from_expr(param, rhs, enum_variants))
        }
        Expr::Block(b) => infer_param_type_from_block(param, b, enum_variants),
        _ => None,
    }
}

fn propagate_call_arg_types_from_block(
    blk: &Block,
    inferred: &mut BTreeMap<String, Vec<Option<Type>>>,
    enum_variants: &BTreeMap<String, String>,
) {
    for s in &blk.stmts {
        if let Stmt::Let { value, .. }
        | Stmt::Var { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::Return { value, .. }
        | Stmt::Expr { expr: value, .. } = s
        {
            propagate_call_arg_types_from_expr(value, inferred, enum_variants);
        }
    }
    if let Some(t) = &blk.tail {
        propagate_call_arg_types_from_expr(t, inferred, enum_variants);
    }
}

fn propagate_call_arg_types_from_expr(
    e: &Expr,
    inferred: &mut BTreeMap<String, Vec<Option<Type>>>,
    enum_variants: &BTreeMap<String, String>,
) {
    match e {
        Expr::Call { name, args } => {
            if let Some(slots) = inferred.get_mut(name) {
                for (slot, arg) in slots.iter_mut().zip(args.iter()) {
                    if slot.is_none()
                        && let Some(arg_ty) = simple_expr_type(arg, enum_variants)
                    {
                        *slot = Some(arg_ty);
                    }
                }
            }
            for a in args {
                propagate_call_arg_types_from_expr(a, inferred, enum_variants);
            }
        }
        Expr::BinOp { lhs, rhs, .. } => {
            propagate_call_arg_types_from_expr(lhs, inferred, enum_variants);
            propagate_call_arg_types_from_expr(rhs, inferred, enum_variants);
        }
        Expr::If { cond, then_expr, else_expr } => {
            propagate_call_arg_types_from_expr(cond, inferred, enum_variants);
            propagate_call_arg_types_from_expr(then_expr, inferred, enum_variants);
            propagate_call_arg_types_from_expr(else_expr, inferred, enum_variants);
        }
        Expr::Block(b) => propagate_call_arg_types_from_block(b, inferred, enum_variants),
        _ => {}
    }
}

fn simple_expr_type(e: &Expr, _enum_variants: &BTreeMap<String, String>) -> Option<Type> {
    match e {
        Expr::IntLit(_) => Some(Type::Int),
        Expr::BoolLit(_) => Some(Type::Bool),
        Expr::StrLit(_) => Some(Type::Named("String".to_string())),
        Expr::EnumVariant { enum_name, .. } => Some(Type::Named(enum_name.clone())),
        Expr::RecordLit { type_name, .. } => Some(Type::Named(type_name.clone())),
        _ => None,
    }
}

fn infer_block_return_ty(
    blk: &Block,
    params: &[Param],
    _all_fns: &BTreeMap<String, Vec<Option<Type>>>,
) -> Type {
    if let Some(t) = &blk.tail {
        match t.as_ref() {
            Expr::StrLit(_) => return Type::Named("String".to_string()),
            Expr::BoolLit(_) => return Type::Bool,
            Expr::If { then_expr, .. } => {
                if matches!(then_expr.as_ref(), Expr::StrLit(_)) {
                    return Type::Named("String".to_string());
                }
            }
            Expr::Var(v) => {
                if let Some(p) = params.iter().find(|p| p.name == *v)
                    && p.ty != Type::Named("_Inferred".to_string())
                {
                    return p.ty.clone();
                }
            }
            _ => {}
        }
    }
    Type::Int
}

fn to_pascal_case(snake: &str) -> String {
    snake
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chs = part.chars();
            match chs.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chs.as_str()),
                None => String::new(),
            }
        })
        .collect()
}

fn to_snake_case(pascal: &str) -> String {
    let mut out = String::new();
    for (idx, c) in pascal.char_indices() {
        if c.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;
    use crate::vm_full_compiler::VmVal;

    #[test]
    fn direct_lowers_dual_mode_vault_match_and_executes_without_string_concat() {
        let brace = "\
Status = Open | Closed | Frozen

Vault {
  buyer = 100
  seller = 0
  always buyer >= 0 && seller >= 0
  keep buyer + seller
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}

score(s) = match s {
  Open => 10
  Closed => 20
  _ => 30
}

main() = score(Status.Closed)
";
        let indent = "\
Status = Open | Closed | Frozen

Vault:
  buyer = 100
  seller = 0
  always buyer >= 0 && seller >= 0
  keep buyer + seller
  pay(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt

score(s) = match s:
  Open => 10
  Closed => 20
  _ => 30

main() = score(Status.Closed)
";
        fn strip_spans(val: &mut serde_json::Value) {
            match val {
                serde_json::Value::Object(map) => {
                    map.remove("span");
                    for v in map.values_mut() {
                        strip_spans(v);
                    }
                }
                serde_json::Value::Array(arr) => {
                    for v in arr {
                        strip_spans(v);
                    }
                }
                _ => {}
            }
        }
        let (l_brace, _b1, vm1) = compile_and_run_unified_gift("main.gift", brace, "main").unwrap();
        let (l_indent, _b2, vm2) = compile_and_run_unified_gift("main.gift", indent, "main").unwrap();
        let mut designs_b = serde_json::to_value(&l_brace.program.designs).unwrap();
        let mut designs_i = serde_json::to_value(&l_indent.program.designs).unwrap();
        let mut fns_b = serde_json::to_value(&l_brace.program.functions).unwrap();
        let mut fns_i = serde_json::to_value(&l_indent.program.functions).unwrap();
        strip_spans(&mut designs_b);
        strip_spans(&mut designs_i);
        strip_spans(&mut fns_b);
        strip_spans(&mut fns_i);
        assert_eq!(designs_b, designs_i);
        assert_eq!(fns_b, fns_i);
        assert_eq!(vm1.value, VmVal::Int(20));
        assert_eq!(vm2.value, VmVal::Int(20));
    }

    #[test]
    fn enforces_fe01_paren_ctor_fe03_zero_shadow_and_fe04_port_contract() {
        // FE-01: brace struct ctor blocked cleanly
        let bad_ctor = "Vault { buyer = 100 }\nmain() = Vault { buyer: 10 }\n";
        let err = lower_unified_source_to_program("t.gift", bad_ctor).unwrap_err();
        assert_eq!(err[0].code, "E-SYN-CTOR-REQUIRES-PARENS");

        // FE-03: entity param shadowing entity field blocked
        let shadow = "Vault {\n  buyer = 100\n  pay(buyer) { buyer - 1 }\n}\n";
        let err_s = lower_unified_source_to_program("t.gift", shadow).unwrap_err();
        assert_eq!(err_s[0].code, "E-SCOPE-FIELD-SHADOW");

        // FE-04: unannotated port param blocked
        let bad_port = "port Net {\n  fetch(id) -> Int\n}\n";
        let err_p = lower_unified_source_to_program("t.gift", bad_port).unwrap_err();
        assert_eq!(err_p[0].code, "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED");
    }

    #[test]
    fn enforces_fe05_port_overflow_and_schema_lock_widening_and_qfnia() {
        let overflow_port = "port Wire {\n  always 0 <= amt && amt <= 255\n  send(amt: Int) -> Int\n}\nmain() = Wire.send(300)\n";
        let err_o = lower_unified_source_to_program("p.gift", overflow_port).unwrap_err();
        assert_eq!(err_o[0].code, "E-RANGE-PORT-OVERFLOW");

        let unguarded_mul = "mul_bad(a: Int, b: Int) -> Int = a * b\n";
        let err_q = lower_unified_source_to_program("q.gift", unguarded_mul).unwrap_err();
        assert_eq!(err_q[0].code, "E-VER-NONLINEAR-UNPROVED");

        let nary = "\
Escrow3 {
  buyer = 100
  seller = 100
  fee = 55
  always buyer >= 0 && seller >= 0 && fee >= 0
  keep buyer + seller + fee <= 255
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}
main() = 1
";
        let (rep, _chk) = check_unified_gift("escrow.gift", nary).unwrap();
        assert_eq!(rep.field_intervals["Escrow3.fee"], ValueInterval::new(0, 255));
        let warn = audit_schema_lock_widening(&rep.entity_layouts, "{\"Escrow3\": 1}");
        assert_eq!(warn.len(), 1);
        assert_eq!(warn[0].code, "W-OWN-LAYOUT-WIDENED");
    }
}
