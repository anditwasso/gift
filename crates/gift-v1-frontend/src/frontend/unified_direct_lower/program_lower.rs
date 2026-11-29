//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use super::*;

// ============================================================================
// P-1 CST -> Canonical crate::Program Direct Lowering (Track 3 / ADR-072)
// ============================================================================

/// Splits a generic argument list on top-level commas (ignoring commas inside nested `<...>` / `[...]`).
fn split_top_level_args(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth_angle: usize = 0;
    let mut depth_bracket: usize = 0;
    let mut depth_paren: usize = 0;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            ',' if depth_angle == 0 && depth_bracket == 0 && depth_paren == 0 => {
                let seg = s[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Finds the first top-level colon outside `<...>` / `[...]` / `(...)` (used to parse `[K: V]` and named payload fields).
fn find_top_level_colon(s: &str) -> Option<usize> {
    let mut depth_angle: usize = 0;
    let mut depth_bracket: usize = 0;
    let mut depth_paren: usize = 0;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            ':' if depth_angle == 0 && depth_bracket == 0 && depth_paren == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

/// Parses P-1 type text into a `HirType`.
pub(super) fn parse_hir_type_str(raw: &str) -> HirType {
    parse_hir_type_str_depth(raw, 0)
}

fn parse_hir_type_str_depth(raw: &str, depth: usize) -> HirType {
    if depth >= MAX_RECURSION_DEPTH {
        return HirType::Unknown;
    }
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" {
        return HirType::Unit;
    }
    if s == "!" || s == "Never" {
        return HirType::Never;
    }
    if s == "_" || s == "Inferred" {
        return HirType::Unknown;
    }
    if let Some(rest) = s.strip_prefix("Fn(") {
        let mut paren_depth = 1usize;
        let mut close_idx = None;
        for (idx, ch) in rest.char_indices() {
            match ch {
                '(' => paren_depth = paren_depth.saturating_add(1),
                ')' => {
                    paren_depth = paren_depth.saturating_sub(1);
                    if paren_depth == 0 {
                        close_idx = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(close_idx) = close_idx
            && let Some(ret_src) = rest[close_idx + 1..].trim().strip_prefix("->")
        {
            let params = split_top_level_args(&rest[..close_idx])
                .into_iter()
                .map(|param| parse_hir_type_str_depth(param, depth + 1))
                .collect();
            let ret = parse_hir_type_str_depth(ret_src.trim(), depth + 1);
            return HirType::Fn {
                params,
                ret: Box::new(ret),
            };
        }
        return HirType::Unknown;
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        if let Some(colon_idx) = find_top_level_colon(inner) {
            let k = parse_hir_type_str_depth(&inner[..colon_idx], depth + 1);
            let v = parse_hir_type_str_depth(&inner[colon_idx + 1..], depth + 1);
            return HirType::Map(Box::new(k), Box::new(v));
        }
        return HirType::List(Box::new(parse_hir_type_str_depth(inner, depth + 1)));
    }
    if let (Some(lt), Some(gt)) = (s.find('<'), s.rfind('>'))
        && lt < gt
    {
        let base = s[..lt].trim();
        let args: Vec<HirType> = split_top_level_args(&s[lt + 1..gt])
            .into_iter()
            .map(|arg| parse_hir_type_str_depth(arg, depth + 1))
            .collect();
        return match base {
            "List" if args.len() == 1 => HirType::List(Box::new(args[0].clone())),
            "Set" if args.len() == 1 => HirType::Set(Box::new(args[0].clone())),
            "Map" if args.len() == 2 => {
                HirType::Map(Box::new(args[0].clone()), Box::new(args[1].clone()))
            }
            "Decimal" => {
                let raw_args = split_top_level_args(&s[lt + 1..gt]);
                match raw_args.as_slice() {
                    [a0] => {
                        if let Ok(scale) = a0.trim().parse::<u8>() {
                            HirType::Decimal {
                                unit: "d".to_string(),
                                scale,
                            }
                        } else {
                            HirType::Decimal {
                                unit: a0.trim().to_string(),
                                scale: 0,
                            }
                        }
                    }
                    [u, sc] => HirType::Decimal {
                        unit: u.trim().to_string(),
                        scale: sc.trim().parse::<u8>().unwrap_or(0),
                    },
                    _ => HirType::Decimal {
                        unit: "d".to_string(),
                        scale: 0,
                    },
                }
            }
            _ => HirType::Named(base.to_string(), args),
        };
    }
    match s {
        "Bool" => HirType::Bool,
        "Int" => HirType::Int,
        "Float" => HirType::Float,
        "Str" => HirType::Str,
        "Duration" => HirType::Duration,
        "Decimal" => HirType::Decimal {
            unit: "d".to_string(),
            scale: 0,
        },
        other => HirType::Named(other.to_string(), Vec::new()),
    }
}

/// Parses P-1 type text into a canonical `crate::Type`.
pub(super) fn parse_core_type_str(raw: &str) -> crate::Type {
    parse_core_type_str_depth(raw, 0)
}

fn parse_core_type_str_depth(raw: &str, depth: usize) -> crate::Type {
    if depth >= MAX_RECURSION_DEPTH {
        return crate::Type::Named("Unit".to_string());
    }
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" {
        return crate::Type::Named("Unit".to_string());
    }
    if let Some(rest) = s.strip_prefix("Fn(") {
        let mut paren_depth = 1usize;
        let mut close_idx = None;
        for (idx, ch) in rest.char_indices() {
            match ch {
                '(' => paren_depth = paren_depth.saturating_add(1),
                ')' => {
                    paren_depth = paren_depth.saturating_sub(1);
                    if paren_depth == 0 {
                        close_idx = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(close_idx) = close_idx
            && let Some(ret_src) = rest[close_idx + 1..].trim().strip_prefix("->")
        {
            let params = split_top_level_args(&rest[..close_idx])
                .into_iter()
                .map(|param| parse_core_type_str_depth(param, depth + 1))
                .collect();
            let ret = parse_core_type_str_depth(ret_src.trim(), depth + 1);
            return crate::Type::Fn {
                params,
                ret: Box::new(ret),
            };
        }
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        if let Some(colon_idx) = find_top_level_colon(inner) {
            let k = parse_core_type_str_depth(&inner[..colon_idx], depth + 1);
            let v = parse_core_type_str_depth(&inner[colon_idx + 1..], depth + 1);
            return crate::Type::Generic {
                name: "BTreeMap".to_string(),
                args: vec![k, v],
            };
        }
        return crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![parse_core_type_str_depth(inner, depth + 1)],
        };
    }
    if let (Some(lt), Some(gt)) = (s.find('<'), s.rfind('>'))
        && lt < gt
    {
        let base = s[..lt].trim();
        let args: Vec<crate::Type> = split_top_level_args(&s[lt + 1..gt])
            .into_iter()
            .map(|arg| parse_core_type_str_depth(arg, depth + 1))
            .collect();
        return crate::Type::Generic {
            name: base.to_string(),
            args,
        };
    }
    match s {
        "Int" | "_" | "Inferred" => crate::Type::Int,
        "Bool" => crate::Type::Bool,
        other => crate::Type::Named(other.to_string()),
    }
}

/// Parses an ADT enum variant payload item (`Type` or `field: Type`) into a canonical `crate::Type`.
fn parse_variant_payload_type(raw: &str) -> crate::Type {
    let trimmed = raw.trim();
    if let Some(colon_idx) = find_top_level_colon(trimmed) {
        let lhs = trimmed[..colon_idx].trim();
        let rhs = trimmed[colon_idx + 1..].trim();
        if !lhs.is_empty()
            && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !rhs.is_empty()
        {
            return parse_core_type_str(rhs);
        }
    }
    parse_core_type_str(trimmed)
}

fn to_core_span(span: Span) -> crate::Span {
    crate::Span::new(
        span.start as usize,
        span.end as usize,
        span.line.max(1) as usize,
        span.col.max(1) as usize,
    )
}

fn format_frontend_diag(diag: &crate::FrontendDiag) -> String {
    format!(
        "[{}] {} ({}:{})",
        diag.code, diag.message, diag.span.line, diag.span.col
    )
}

fn recursion_limit_err(span: crate::Span) -> crate::FrontendDiag {
    crate::FrontendDiag::new(
        "E-LOW-RECURSION-LIMIT",
        format!("maximum lowering recursion depth ({MAX_RECURSION_DEPTH}) exceeded"),
        span,
    )
}

/// Stateful lowering context tracking active lexical scopes for Zone A closure capture
/// checking and accumulating statically lifted non-capturing pure lambda functions.
struct CoreLowerCtx {
    local_scopes: Vec<BTreeSet<String>>,
    lifted_lambdas: Vec<crate::FnDecl>,
    lifted_lambda_names: BTreeSet<String>,
}

impl CoreLowerCtx {
    fn new() -> Self {
        Self {
            local_scopes: Vec::new(),
            lifted_lambdas: Vec::new(),
            lifted_lambda_names: BTreeSet::new(),
        }
    }

    fn push_scope(&mut self) {
        self.local_scopes.push(BTreeSet::new());
    }

    fn pop_scope(&mut self) {
        let _ = self.local_scopes.pop();
    }

    fn bind_local(&mut self, name: impl Into<String>) {
        if let Some(scope) = self.local_scopes.last_mut() {
            scope.insert(name.into());
        }
    }

    fn bind_pattern(&mut self, pattern: &Pattern) {
        if let Some(scope) = self.local_scopes.last_mut() {
            lowerer_expr::collect_pattern_names(pattern, scope);
        }
    }

    fn is_local_bound(&self, name: &str) -> bool {
        self.local_scopes
            .iter()
            .rev()
            .any(|scope| scope.contains(name))
    }

    fn fresh_lambda_name(&mut self, params: &[LambdaParam], body: &Expr, span: Span) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix_bytes = |bytes: &[u8]| {
            for &b in bytes {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix_bytes(&span.start.to_le_bytes());
        mix_bytes(&span.end.to_le_bytes());
        mix_bytes(&span.line.to_le_bytes());
        mix_bytes(&span.col.to_le_bytes());
        for param in params {
            mix_bytes(param.name.as_bytes());
            mix_bytes(b":");
            if let Some(ty) = &param.ty {
                mix_bytes(format!("{ty:?}").as_bytes());
            }
            mix_bytes(b";");
        }
        mix_bytes(format!("{body:?}").as_bytes());
        let base16 = ((hash ^ (hash >> 16) ^ (hash >> 32) ^ (hash >> 48)) & 0xffff) as u16;
        for probe in 0u16..=u16::MAX {
            let candidate = format!("__lambda_{:04x}", base16.wrapping_add(probe));
            if self.lifted_lambda_names.insert(candidate.clone()) {
                return candidate;
            }
        }
        format!("__lambda_{base16:04x}")
    }
}

fn lower_cst_type_to_core(
    ty: &CstType,
    depth: usize,
) -> Result<crate::Type, crate::FrontendDiag> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err(to_core_span(ty.span())));
    }
    match ty {
        CstType::Unit(_) => Ok(crate::Type::Named("Unit".to_string())),
        CstType::List { elem, .. } => Ok(crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![lower_cst_type_to_core(elem, depth + 1)?],
        }),
        CstType::Map { key, val, .. } => Ok(crate::Type::Generic {
            name: "BTreeMap".to_string(),
            args: vec![
                lower_cst_type_to_core(key, depth + 1)?,
                lower_cst_type_to_core(val, depth + 1)?,
            ],
        }),
        CstType::Fn { params, ret, .. } => {
            let mut lowered_params = Vec::with_capacity(params.len());
            for param in params {
                lowered_params.push(lower_cst_type_to_core(param, depth + 1)?);
            }
            let lowered_ret = lower_cst_type_to_core(ret, depth + 1)?;
            Ok(crate::Type::Fn {
                params: lowered_params,
                ret: Box::new(lowered_ret),
            })
        }
        CstType::Named { name, args, .. } => {
            if args.is_empty() {
                Ok(parse_core_type_str(name))
            } else {
                let mut lowered_args = Vec::with_capacity(args.len());
                for arg in args {
                    lowered_args.push(lower_cst_type_to_core(arg, depth + 1)?);
                }
                Ok(crate::Type::Generic {
                    name: name.clone(),
                    args: lowered_args,
                })
            }
        }
    }
}

fn parse_duration_millis(raw: &str) -> i128 {
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|c| *c != '_')
        .collect();
    let base = digits.parse::<i128>().unwrap_or(0);
    let suffix = raw.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_');
    match suffix {
        "ms" => base,
        "s" => base.saturating_mul(1_000),
        "m" | "min" => base.saturating_mul(60_000),
        "h" => base.saturating_mul(3_600_000),
        _ => base,
    }
}

fn lower_cst_literal_to_core(lit: &Literal) -> crate::Expr {
    match lit {
        Literal::Int(s) => {
            let cleaned = s.replace('_', "");
            crate::Expr::IntLit(cleaned.parse::<i128>().unwrap_or(0))
        }
        Literal::Float(s) => crate::Expr::StrLit(s.clone()),
        Literal::Duration(s) => crate::Expr::DurationLit {
            raw: s.clone(),
            millis: parse_duration_millis(s),
        },
        Literal::Unit { raw, .. } => {
            if let Ok(parsed) = crate::decimal_units_lowering::parse_unit_literal(raw) {
                crate::Expr::IntLit(parsed.mantissa)
            } else {
                crate::Expr::StrLit(raw.clone())
            }
        }
        Literal::Str(s) => crate::Expr::StrLit(s.clone()),
        Literal::Bool(b) => crate::Expr::BoolLit(*b),
    }
}

fn lower_cst_when_to_core(
    w: &WhenExpr,
    depth: usize,
    ctx: &mut CoreLowerCtx,
) -> Result<crate::Expr, crate::FrontendDiag> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err(to_core_span(w.span)));
    }
    if w.else_branch.is_none() && matches!(w.cond.as_ref(), Expr::Literal(Literal::Duration(_), _))
    {
        return Ok(crate::Expr::Block(lower_cst_block_to_core(
            &w.then_block,
            depth + 1,
            ctx,
        )?));
    }
    let cond = Box::new(lower_cst_expr_to_core(&w.cond, depth + 1, ctx)?);
    let then_expr = Box::new(crate::Expr::Block(lower_cst_block_to_core(
        &w.then_block,
        depth + 1,
        ctx,
    )?));
    let else_expr = match &w.else_branch {
        Some(branch) => match branch.as_ref() {
            ElseBranch::ElseBlock(b) => Box::new(crate::Expr::Block(lower_cst_block_to_core(
                b,
                depth + 1,
                ctx,
            )?)),
            ElseBranch::ElseWhen(nested) => {
                Box::new(lower_cst_when_to_core(nested, depth + 1, ctx)?)
            }
        },
        None => Box::new(crate::Expr::Block(crate::Block {
            stmts: Vec::new(),
            tail: None,
            span: to_core_span(w.span),
        })),
    };
    Ok(crate::Expr::If {
        cond,
        then_expr,
        else_expr,
    })
}

fn split_pattern_enum_variant(name: &str) -> (String, String) {
    let trimmed = name.trim();
    if let Some(v) = trimmed.strip_prefix('.') {
        return ("_".to_string(), v.to_string());
    }
    if let Some((e, v)) = trimmed.split_once('.') {
        return (e.to_string(), v.to_string());
    }
    ("_".to_string(), trimmed.to_string())
}

fn lower_cst_match_to_core(
    m: &MatchExpr,
    depth: usize,
    ctx: &mut CoreLowerCtx,
) -> Result<crate::Expr, crate::FrontendDiag> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err(to_core_span(m.span)));
    }
    let scrutinee = Box::new(lower_cst_expr_to_core(&m.scrutinee, depth + 1, ctx)?);
    let mut arms = Vec::with_capacity(m.arms.len());
    for arm in &m.arms {
        let (enum_name, variant) = match &arm.pattern {
            Pattern::Construct { name, .. } | Pattern::Ident(name, _) => {
                split_pattern_enum_variant(name)
            }
            Pattern::Wildcard(_) => ("_".to_string(), "_".to_string()),
            Pattern::Literal(lit, _) => ("_".to_string(), format!("{lit:?}")),
        };
        ctx.push_scope();
        ctx.bind_pattern(&arm.pattern);
        let body_res = match &arm.body {
            MatchArmBody::Block(b) => {
                lower_cst_block_to_core(b, depth + 1, ctx).map(crate::Expr::Block)
            }
            MatchArmBody::Expr(e) => lower_cst_expr_to_core(e, depth + 1, ctx),
        };
        ctx.pop_scope();
        let body = body_res?;
        arms.push(crate::MatchArm {
            enum_name,
            variant,
            body,
            span: to_core_span(arm.span),
        });
    }
    Ok(crate::Expr::Match { scrutinee, arms })
}

fn lower_cst_call_args_to_core(
    args: &[CallArg],
    depth: usize,
    ctx: &mut CoreLowerCtx,
) -> Result<Vec<crate::Expr>, crate::FrontendDiag> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let e = match arg {
            CallArg::Positional(e) => lower_cst_expr_to_core(e, depth + 1, ctx)?,
            CallArg::Named { value, .. } => lower_cst_expr_to_core(value, depth + 1, ctx)?,
        };
        out.push(e);
    }
    Ok(out)
}

fn lower_cst_expr_to_core(
    expr: &Expr,
    depth: usize,
    ctx: &mut CoreLowerCtx,
) -> Result<crate::Expr, crate::FrontendDiag> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err(to_core_span(expr.span())));
    }
    match expr {
        Expr::Literal(lit, _) => Ok(lower_cst_literal_to_core(lit)),
        Expr::Wildcard(_) => Ok(crate::Expr::Var("_".to_string())),
        Expr::Ident { name, .. } => {
            if let Some(variant) = name.strip_prefix('.') {
                Ok(crate::Expr::EnumVariant {
                    enum_name: "_".to_string(),
                    variant: variant.to_string(),
                })
            } else {
                Ok(crate::Expr::Var(name.clone()))
            }
        }
        Expr::Break(_) => Ok(crate::Expr::Call {
            name: "break".to_string(),
            args: Vec::new(),
        }),
        Expr::Continue(_) => Ok(crate::Expr::Call {
            name: "continue".to_string(),
            args: Vec::new(),
        }),
        Expr::Unary { op, expr, .. } => {
            let inner = Box::new(lower_cst_expr_to_core(expr, depth + 1, ctx)?);
            Ok(match op {
                UnaryOp::Not => crate::Expr::UnaryNot(inner),
                UnaryOp::Neg => crate::Expr::UnaryNeg(inner),
            })
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let l = lower_cst_expr_to_core(lhs, depth + 1, ctx)?;
            let r = lower_cst_expr_to_core(rhs, depth + 1, ctx)?;
            let mapped = match op {
                BinaryOp::Add => Some(crate::BinOp::Add),
                BinaryOp::Sub => Some(crate::BinOp::Sub),
                BinaryOp::Mul => Some(crate::BinOp::Mul),
                BinaryOp::Div => Some(crate::BinOp::CheckedDiv),
                BinaryOp::Rem => Some(crate::BinOp::CheckedMod),
                BinaryOp::Eq => Some(crate::BinOp::Eq),
                BinaryOp::Ne => Some(crate::BinOp::Ne),
                BinaryOp::Lt => Some(crate::BinOp::Lt),
                BinaryOp::Le => Some(crate::BinOp::Le),
                BinaryOp::Gt => Some(crate::BinOp::Gt),
                BinaryOp::Ge => Some(crate::BinOp::Ge),
                BinaryOp::And => Some(crate::BinOp::And),
                BinaryOp::Or => Some(crate::BinOp::Or),
                BinaryOp::Range | BinaryOp::RangeInclusive => None,
            };
            Ok(match mapped {
                Some(bin_op) => crate::Expr::BinOp {
                    op: bin_op,
                    lhs: Box::new(l),
                    rhs: Box::new(r),
                },
                None => crate::Expr::Call {
                    name: if matches!(op, BinaryOp::RangeInclusive) {
                        "__range_inclusive".to_string()
                    } else {
                        "__range".to_string()
                    },
                    args: vec![l, r],
                },
            })
        }
        Expr::Call { callee, args, .. } => Ok(crate::Expr::Call {
            name: callee.clone(),
            args: lower_cst_call_args_to_core(args, depth, ctx)?,
        }),
        Expr::IndirectCall { callee, args, span } => match callee.as_ref() {
            Expr::Ident { name, .. } => Ok(crate::Expr::Call {
                name: name.clone(),
                args: lower_cst_call_args_to_core(args, depth, ctx)?,
            }),
            Expr::Lambda { .. } => {
                let lowered_callee = lower_cst_expr_to_core(callee, depth + 1, ctx)?;
                let lowered_args = lower_cst_call_args_to_core(args, depth, ctx)?;
                if let crate::Expr::Var(lambda_name) = lowered_callee {
                    Ok(crate::Expr::Call {
                        name: lambda_name,
                        args: lowered_args,
                    })
                } else {
                    Err(crate::FrontendDiag::new(
                        "E-W2-INDIRECT-CALL",
                        "function call target is not a statically named function",
                        to_core_span(*span),
                    ))
                }
            }
            _ => Err(crate::FrontendDiag::new(
                "E-W2-INDIRECT-CALL",
                "function call target is not a statically named function",
                to_core_span(*span),
            )),
        },
        Expr::Lambda { params, body, span } => {
            let mut bound: BTreeSet<String> =
                params.iter().map(|param| param.name.clone()).collect();
            let mut free = BTreeSet::new();
            lowerer_expr::collect_free_expr_names(body, &mut bound, &mut free, 0);
            let captures: Vec<String> = free
                .into_iter()
                .filter(|name| ctx.is_local_bound(name))
                .collect();
            if !captures.is_empty() {
                return Err(crate::FrontendDiag::new(
                    crate::diagnostic_catalog_ssot::ERR_E_OWN_CAPTURE_ZONE_A,
                    format!(
                        "Zone A non-capturing function value cannot capture: {}",
                        captures.join(", ")
                    ),
                    to_core_span(*span),
                ));
            }

            let mut lowered_params = Vec::with_capacity(params.len());
            let mut param_env: BTreeMap<String, HirType> = BTreeMap::new();
            for param in params {
                let core_ty = match &param.ty {
                    Some(cst_ty) if !is_omitted_cst_type(cst_ty) => {
                        lower_cst_type_to_core(cst_ty, depth + 1)?
                    }
                    _ => crate::Type::Int,
                };
                param_env.insert(
                    param.name.clone(),
                    parse_hir_type_str(&core_ty.to_gift_string()),
                );
                lowered_params.push(crate::Param {
                    name: param.name.clone(),
                    ty: core_ty,
                    span: to_core_span(param.span),
                });
            }

            ctx.push_scope();
            for param in params {
                ctx.bind_local(param.name.clone());
            }
            let lowered_body_res = lower_cst_expr_to_core(body, depth + 1, ctx);
            ctx.pop_scope();
            let lowered_body = lowered_body_res?;

            let ret_ty = quick_cst_expr_type(body, &param_env, 0)
                .map(|ty| hir_type_to_core_type(&ty))
                .unwrap_or(crate::Type::Int);
            let lambda_name = ctx.fresh_lambda_name(params, body, *span);
            let core_span = to_core_span(*span);
            ctx.lifted_lambdas.push(crate::FnDecl {
                name: lambda_name.clone(),
                type_params: Vec::new(),
                params: lowered_params,
                ret_ty,
                effects: BTreeSet::new(),
                body: crate::Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(lowered_body)),
                    span: core_span,
                },
                span: core_span,
            });
            Ok(crate::Expr::Var(lambda_name))
        }
        Expr::Construct {
            type_name, args, ..
        } => {
            if let Some(variant) = type_name.strip_prefix('.') {
                if args.is_empty() {
                    return Ok(crate::Expr::EnumVariant {
                        enum_name: "_".to_string(),
                        variant: variant.to_string(),
                    });
                }
                return Ok(crate::Expr::Call {
                    name: type_name.clone(),
                    args: lower_cst_call_args_to_core(args, depth, ctx)?,
                });
            }
            let mut fields = Vec::with_capacity(args.len());
            for (i, arg) in args.iter().enumerate() {
                let entry = match arg {
                    CallArg::Named { name, value, .. } => (
                        name.clone(),
                        lower_cst_expr_to_core(value, depth + 1, ctx)?,
                    ),
                    CallArg::Positional(value) => (
                        format!("_{i}"),
                        lower_cst_expr_to_core(value, depth + 1, ctx)?,
                    ),
                };
                fields.push(entry);
            }
            Ok(crate::Expr::RecordLit {
                type_name: type_name.clone(),
                fields,
            })
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            ..
        } => {
            let mut full_args = Vec::with_capacity(args.len() + 1);
            full_args.push(lower_cst_expr_to_core(receiver, depth + 1, ctx)?);
            full_args.extend(lower_cst_call_args_to_core(args, depth, ctx)?);
            Ok(crate::Expr::Call {
                name: method.clone(),
                args: full_args,
            })
        }
        Expr::FieldAccess {
            receiver, field, ..
        } => Ok(crate::Expr::FieldAccess {
            target: Box::new(lower_cst_expr_to_core(receiver, depth + 1, ctx)?),
            field: field.clone(),
        }),
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            // ADR-074: multidimensional indexing `m[i, j, ...]` deterministically lowers to nested `__index` expressions.
            let mut acc = crate::Expr::Call {
                name: "__index".to_string(),
                args: vec![
                    lower_cst_expr_to_core(target, depth + 1, ctx)?,
                    lower_cst_expr_to_core(index, depth + 1, ctx)?,
                ],
            };
            for extra in extra_indices {
                acc = crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![acc, lower_cst_expr_to_core(extra, depth + 1, ctx)?],
                };
            }
            Ok(acc)
        }
        Expr::ListLit { elements, .. } => {
            let mut args = Vec::with_capacity(elements.len());
            for el in elements {
                args.push(lower_cst_expr_to_core(el, depth + 1, ctx)?);
            }
            Ok(crate::Expr::Call {
                name: "__list".to_string(),
                args,
            })
        }
        Expr::MapLit { entries, .. } => {
            let mut args = Vec::with_capacity(entries.len() * 2);
            for (k, v) in entries {
                args.push(lower_cst_expr_to_core(k, depth + 1, ctx)?);
                args.push(lower_cst_expr_to_core(v, depth + 1, ctx)?);
            }
            Ok(crate::Expr::Call {
                name: "__map".to_string(),
                args,
            })
        }
        Expr::SetLit { elements, .. } => {
            let mut args = Vec::with_capacity(elements.len());
            for el in elements {
                args.push(lower_cst_expr_to_core(el, depth + 1, ctx)?);
            }
            Ok(crate::Expr::Call {
                name: "__set".to_string(),
                args,
            })
        }
        Expr::When(w) => lower_cst_when_to_core(w, depth + 1, ctx),
        Expr::Match(m) => lower_cst_match_to_core(m, depth + 1, ctx),
        Expr::IncompleteMemberAccess { base, .. } => Ok(crate::Expr::FieldAccess {
            target: Box::new(lower_cst_expr_to_core(base, depth + 1, ctx)?),
            field: String::new(),
        }),
        Expr::IncompleteLeadingDotVariant { .. } => Ok(crate::Expr::EnumVariant {
            enum_name: "_".to_string(),
            variant: String::new(),
        }),
        Expr::Try { expr, .. } => Ok(crate::Expr::Call {
            name: "__try".to_string(),
            args: vec![lower_cst_expr_to_core(expr, depth + 1, ctx)?],
        }),
    }
}

fn collect_mutated_bindings_when(w: &WhenExpr, out: &mut BTreeSet<String>, depth: usize) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    collect_mutated_bindings_block(&w.then_block, out, depth + 1);
    if let Some(branch) = &w.else_branch {
        match branch.as_ref() {
            ElseBranch::ElseBlock(b) => collect_mutated_bindings_block(b, out, depth + 1),
            ElseBranch::ElseWhen(nested) => collect_mutated_bindings_when(nested, out, depth + 1),
        }
    }
}

fn collect_mutated_bindings_block(block: &Block, out: &mut BTreeSet<String>, depth: usize) {
    collect_mutated_bindings_block_scoped(block, out, depth, false);
}

fn collect_mutated_bindings_block_scoped(
    block: &Block,
    out: &mut BTreeSet<String>,
    depth: usize,
    in_loop: bool,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    for stmt in &block.stmts {
        match stmt {
            Stmt::StateTransition { target, op, .. } => {
                if (in_loop || matches!(op, TransitionOp::AddAssign | TransitionOp::SubAssign))
                    && let Expr::Ident { name, .. } = target
                {
                    out.insert(name.clone());
                }
            }
            Stmt::For { body, .. } => {
                collect_mutated_bindings_block_scoped(body, out, depth + 1, true);
            }
            Stmt::Check { else_block, .. } => {
                collect_mutated_bindings_block_scoped(else_block, out, depth + 1, in_loop);
            }
            Stmt::When(w) | Stmt::Expr(Expr::When(w)) => {
                if in_loop {
                    collect_mutated_bindings_when(w, out, depth + 1);
                }
            }
            Stmt::Match(m) | Stmt::Expr(Expr::Match(m)) => {
                for arm in &m.arms {
                    if let MatchArmBody::Block(b) = &arm.body {
                        collect_mutated_bindings_block_scoped(b, out, depth + 1, in_loop);
                    }
                }
            }
            Stmt::Bind(_) | Stmt::Expr(_) => {}
        }
    }
}

fn lower_cst_block_to_core(
    block: &Block,
    depth: usize,
    ctx: &mut CoreLowerCtx,
) -> Result<crate::Block, crate::FrontendDiag> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err(to_core_span(block.span)));
    }
    let mut mutated_bindings = BTreeSet::new();
    collect_mutated_bindings_block(block, &mut mutated_bindings, 0);
    let mut stmts = Vec::with_capacity(block.stmts.len());
    let mut tail: Option<Box<crate::Expr>> = None;
    let total = block.stmts.len();

    ctx.push_scope();
    let result: Result<(), crate::FrontendDiag> = (|| {
        for (idx, stmt) in block.stmts.iter().enumerate() {
            let is_last = idx + 1 == total;
            match stmt {
                Stmt::Bind(b) => match &b.pattern {
                    Pattern::Ident(n, _) => {
                        let span = to_core_span(b.span);
                        let value = lower_cst_expr_to_core(&b.value, depth + 1, ctx)?;
                        ctx.bind_local(n.clone());
                        if mutated_bindings.contains(n) {
                            stmts.push(crate::Stmt::Var {
                                name: n.clone(),
                                ty: None,
                                value,
                                span,
                            });
                        } else {
                            stmts.push(crate::Stmt::Let {
                                name: n.clone(),
                                ty: None,
                                value,
                                span,
                            });
                        }
                    }
                    Pattern::Construct { fields, .. } => {
                        // ADR-074: constructor destructuring patterns (including trailing `..`) pass through deterministically, binding only explicit fields.
                        let value = lower_cst_expr_to_core(&b.value, depth + 1, ctx)?;
                        ctx.bind_pattern(&b.pattern);
                        if fields.is_empty() {
                            stmts.push(crate::Stmt::Let {
                                name: "_".to_string(),
                                ty: None,
                                value,
                                span: to_core_span(b.span),
                            });
                        } else {
                            let tmp_name = format!("__pat_{idx}");
                            stmts.push(crate::Stmt::Let {
                                name: tmp_name.clone(),
                                ty: None,
                                value,
                                span: to_core_span(b.span),
                            });
                            for field in fields {
                                let bound_name = match &field.binding {
                                    Some(Pattern::Ident(alias, _)) => alias.clone(),
                                    Some(Pattern::Wildcard(_)) => "_".to_string(),
                                    None => field.name.clone(),
                                    _ => field.name.clone(),
                                };
                                stmts.push(crate::Stmt::Let {
                                    name: bound_name,
                                    ty: None,
                                    value: crate::Expr::FieldAccess {
                                        target: Box::new(crate::Expr::Var(tmp_name.clone())),
                                        field: field.name.clone(),
                                    },
                                    span: to_core_span(field.span),
                                });
                            }
                        }
                    }
                    _ => {
                        let value = lower_cst_expr_to_core(&b.value, depth + 1, ctx)?;
                        ctx.bind_pattern(&b.pattern);
                        stmts.push(crate::Stmt::Let {
                            name: "_".to_string(),
                            ty: None,
                            value,
                            span: to_core_span(b.span),
                        });
                    }
                },
                Stmt::Check {
                    cond,
                    else_block,
                    span,
                    ..
                } => {
                    if let Some((variant_name, variant_args)) =
                        extract_leading_dot_check_variant(else_block)
                    {
                        // ADR-074: `check cond else .Variant(...)` automatically desugars to
                        // `when !cond { return Outcome::Fail(.Variant(...)) }`.
                        let variant_expr = if variant_args.is_empty() {
                            crate::Expr::EnumVariant {
                                enum_name: "_".to_string(),
                                variant: variant_name.trim_start_matches('.').to_string(),
                            }
                        } else {
                            crate::Expr::Call {
                                name: variant_name.to_string(),
                                args: lower_cst_call_args_to_core(variant_args, depth, ctx)?,
                            }
                        };
                        let outcome_fail = crate::Expr::Call {
                            name: "Outcome::Fail".to_string(),
                            args: vec![variant_expr],
                        };
                        let check_span = to_core_span(*span);
                        stmts.push(crate::Stmt::Expr {
                            expr: crate::Expr::If {
                                cond: Box::new(crate::Expr::UnaryNot(Box::new(
                                    lower_cst_expr_to_core(cond, depth + 1, ctx)?,
                                ))),
                                then_expr: Box::new(crate::Expr::Block(crate::Block {
                                    stmts: vec![crate::Stmt::Return {
                                        value: outcome_fail,
                                        span: to_core_span(else_block.span),
                                    }],
                                    tail: None,
                                    span: to_core_span(else_block.span),
                                })),
                                else_expr: Box::new(crate::Expr::Block(crate::Block {
                                    stmts: Vec::new(),
                                    tail: None,
                                    span: check_span,
                                })),
                            },
                            span: check_span,
                        });
                    } else {
                        stmts.push(crate::Stmt::Expr {
                            expr: crate::Expr::If {
                                cond: Box::new(lower_cst_expr_to_core(cond, depth + 1, ctx)?),
                                then_expr: Box::new(crate::Expr::BoolLit(true)),
                                else_expr: Box::new(crate::Expr::Block(lower_cst_block_to_core(
                                    else_block,
                                    depth + 1,
                                    ctx,
                                )?)),
                            },
                            span: to_core_span(*span),
                        });
                    }
                }
                Stmt::For {
                    var,
                    iter,
                    body,
                    span,
                    ..
                } => {
                    let (start, end) = match iter {
                        Expr::Binary {
                            op: BinaryOp::Range | BinaryOp::RangeInclusive,
                            lhs,
                            rhs,
                            ..
                        } => (
                            lower_cst_expr_to_core(lhs, depth + 1, ctx)?,
                            lower_cst_expr_to_core(rhs, depth + 1, ctx)?,
                        ),
                        other => (
                            crate::Expr::IntLit(0),
                            lower_cst_expr_to_core(other, depth + 1, ctx)?,
                        ),
                    };
                    ctx.push_scope();
                    ctx.bind_local(var.clone());
                    let body_res = lower_cst_block_to_core(body, depth + 1, ctx);
                    ctx.pop_scope();
                    stmts.push(crate::Stmt::For {
                        var: var.clone(),
                        start,
                        end,
                        body: body_res?,
                        span: to_core_span(*span),
                    });
                }
                Stmt::When(w) => {
                    let expr = lower_cst_when_to_core(w, depth + 1, ctx)?;
                    if is_last {
                        tail = Some(Box::new(expr));
                    } else {
                        stmts.push(crate::Stmt::Expr {
                            expr,
                            span: to_core_span(w.span),
                        });
                    }
                }
                Stmt::Match(m) => {
                    let expr = lower_cst_match_to_core(m, depth + 1, ctx)?;
                    if is_last {
                        tail = Some(Box::new(expr));
                    } else {
                        stmts.push(crate::Stmt::Expr {
                            expr,
                            span: to_core_span(m.span),
                        });
                    }
                }
                Stmt::StateTransition {
                    target,
                    op,
                    value,
                    span,
                } => {
                    // Index targets (`xs[i] <- v`) are lowered to the explicit `__index_set`
                    // intrinsic instead of being dropped into an unnamed assignment. Both
                    // backends fail closed on it, so the construct can never silently lose
                    // its write effect.
                    if matches!(target, Expr::Index { .. }) {
                        let mut args = vec![
                            lower_cst_expr_to_core(target, depth + 1, ctx)?,
                            lower_cst_expr_to_core(value, depth + 1, ctx)?,
                        ];
                        if !matches!(op, TransitionOp::Assign) {
                            args.push(crate::Expr::StrLit(match op {
                                TransitionOp::AddAssign => "+=".to_string(),
                                TransitionOp::SubAssign => "-=".to_string(),
                                TransitionOp::Assign => "=".to_string(),
                            }));
                        }
                        stmts.push(crate::Stmt::Expr {
                            expr: crate::Expr::Call {
                                name: "__index_set".to_string(),
                                args,
                            },
                            span: to_core_span(*span),
                        });
                    } else {
                        let target_name = match target {
                            Expr::Ident { name, .. } => name.clone(),
                            Expr::FieldAccess { field, .. } => field.clone(),
                            _ => "_".to_string(),
                        };
                        let rhs = lower_cst_expr_to_core(value, depth + 1, ctx)?;
                        let assigned = match op {
                            TransitionOp::Assign => rhs,
                            TransitionOp::AddAssign => crate::Expr::BinOp {
                                op: crate::BinOp::Add,
                                lhs: Box::new(lower_cst_expr_to_core(target, depth + 1, ctx)?),
                                rhs: Box::new(rhs),
                            },
                            TransitionOp::SubAssign => crate::Expr::BinOp {
                                op: crate::BinOp::Sub,
                                lhs: Box::new(lower_cst_expr_to_core(target, depth + 1, ctx)?),
                                rhs: Box::new(rhs),
                            },
                        };
                        stmts.push(crate::Stmt::Assign {
                            name: target_name,
                            value: assigned,
                            span: to_core_span(*span),
                        });
                    }
                }
                Stmt::Expr(e) => {
                    let lowered = lower_cst_expr_to_core(e, depth + 1, ctx)?;
                    if is_last {
                        tail = Some(Box::new(lowered));
                    } else {
                        stmts.push(crate::Stmt::Expr {
                            expr: lowered,
                            span: to_core_span(e.span()),
                        });
                    }
                }
            }
        }
        Ok(())
    })();
    ctx.pop_scope();
    result?;

    Ok(crate::Block {
        stmts,
        tail,
        span: to_core_span(block.span),
    })
}

/// Lowers the preserved `body_src` of `CstItem::Fn` into a canonical `crate::Block`.
///
/// Parse priority:
///
///   Direct P-1 lexer/CST lowering (wrapped in a `decide` block), natively supporting `bind`/`when`/`match`/`for`/`check`;
///
///   Fallback to canonical `crate::parse` (supporting explicit `let`/`if`/`return` blocks);
///
///   If still empty or non-statement text, preserve `body_src` semantics verbatim to avoid data loss.
fn lower_fn_body_src(
    params: &[(String, String)],
    ret_type: Option<&str>,
    body_src: &str,
    span: crate::Span,
    depth: usize,
    ctx: &mut CoreLowerCtx,
) -> Result<crate::Block, crate::FrontendDiag> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err(span));
    }
    let trimmed = body_src.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .map(str::trim)
        .unwrap_or(trimmed);

    if inner.is_empty() {
        return Ok(crate::Block {
            stmts: Vec::new(),
            tail: None,
            span,
        });
    }

    let param_list: String = params
        .iter()
        .map(|(n, t)| format!("{n}: {t}"))
        .collect::<Vec<_>>()
        .join(", ");
    let ret_suffix = match ret_type {
        Some(rt) if !rt.trim().is_empty() => format!(" -> {}", rt.trim()),
        _ => String::new(),
    };

    // Path 1: Native P-1 block parsing (lossless direct lowering)
    let p1_wrapper = format!("decide __p1_body({param_list}){ret_suffix} {{ {inner} }}");
    let lex_out = crate::unified_lexer::lex(&p1_wrapper);
    if lex_out.diagnostics.is_empty() {
        let cst = crate::unified_cst::parse(&lex_out.tokens);
        if cst.diagnostics.is_empty()
            && let Some(CstItem::Decide(d)) = cst.items.first()
        {
            return lower_cst_block_to_core(&d.body, depth + 1, ctx);
        }
    }

    // Path 2: Canonical Gift v1 block parser fallback
    let v1_ret = ret_type
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Int");
    let v1_wrapper = format!("fn __p1_body({param_list}) -> {v1_ret} {{ {inner} }}");
    if let Ok(prog) = crate::parse(&v1_wrapper)
        && let Some(func) = prog.functions.into_iter().next()
    {
        return Ok(func.body);
    }

    // Path 3: Preserve raw body semantics as fallback
    Ok(crate::Block {
        stmts: Vec::new(),
        tail: Some(Box::new(crate::Expr::StrLit(inner.to_string()))),
        span,
    })
}

const ADR074_EVIDENCE_META_CALL: &str = "__evidence_by";

/// Recognizes the ADR-074 `check cond else .Variant(...)` single-variant early-exit block form in CST.
pub(super) fn extract_leading_dot_check_variant(else_block: &Block) -> Option<(&str, &[CallArg])> {
    if else_block.stmts.len() != 1 {
        return None;
    }
    match &else_block.stmts[0] {
        Stmt::Expr(Expr::Construct {
            type_name, args, ..
        }) if type_name.starts_with('.') => Some((type_name.as_str(), args.as_slice())),
        _ => None,
    }
}

/// Extracts all invariant `by Path` witness slots from lowered `crate::Program` IR contract metadata (ADR-074).
pub fn extract_invariant_evidence(program: &crate::Program) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for design in &program.designs {
        for spec in &design.specs {
            if let crate::DesignSpecItem::Must(crate::Expr::Call { name, args }) = spec
                && name == ADR074_EVIDENCE_META_CALL
                && args.len() == 3
                && let (
                    crate::Expr::StrLit(_kind),
                    crate::Expr::StrLit(inv_name),
                    crate::Expr::StrLit(proof_path),
                ) = (&args[0], &args[1], &args[2])
            {
                out.insert(inv_name.clone(), proof_path.clone());
            }
        }
    }
    out
}

/// Returns whether a raw P-1 type annotation represents a Pure-Intent omitted/inferred type (`"_"` / `"Inferred"`).
pub(super) fn is_omitted_type_str(raw: &str) -> bool {
    matches!(raw.trim(), "" | "_" | "Inferred")
}

/// Returns whether a CST type node represents a Pure-Intent omitted/inferred type (`"_"` / `"Inferred"`).
pub(super) fn is_omitted_cst_type(ty: &CstType) -> bool {
    matches!(
        ty,
        CstType::Named { name, args, .. }
            if args.is_empty() && matches!(name.trim(), "" | "_" | "Inferred")
    )
}

fn record_type_hint(
    hints: &mut BTreeMap<String, (HirType, u8)>,
    name: &str,
    ty: HirType,
    strength: u8,
) {
    if name.is_empty() || name == "_" || matches!(ty, HirType::Unknown) {
        return;
    }
    match hints.get(name) {
        Some((_, existing_strength)) if *existing_strength >= strength => {}
        _ => {
            hints.insert(name.to_string(), (ty, strength));
        }
    }
}

fn extract_usage_target(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Ident { name, .. } => Some(name.as_str()),
        Expr::FieldAccess { field, .. } => Some(field.as_str()),
        _ => None,
    }
}

fn quick_cst_when_type(
    w: &WhenExpr,
    known: &BTreeMap<String, HirType>,
    depth: usize,
) -> Option<HirType> {
    if depth >= MAX_RECURSION_DEPTH {
        return None;
    }
    let then_ty = infer_cst_block_tail_hir_type_opt(&w.then_block, known, depth + 1);
    let else_ty = match &w.else_branch {
        Some(branch) => match branch.as_ref() {
            ElseBranch::ElseBlock(b) => infer_cst_block_tail_hir_type_opt(b, known, depth + 1),
            ElseBranch::ElseWhen(nested) => quick_cst_when_type(nested, known, depth + 1),
        },
        None => Some(HirType::Unit),
    };
    match (then_ty, else_ty) {
        (Some(t), Some(e)) => Some(t.unify(&e)),
        (Some(t), None) => Some(t),
        (None, Some(e)) => Some(e),
        (None, None) => None,
    }
}

fn quick_cst_match_type(
    m: &MatchExpr,
    known: &BTreeMap<String, HirType>,
    depth: usize,
) -> Option<HirType> {
    if depth >= MAX_RECURSION_DEPTH {
        return None;
    }
    let mut acc: Option<HirType> = None;
    for arm in &m.arms {
        let arm_ty = match &arm.body {
            MatchArmBody::Block(b) => infer_cst_block_tail_hir_type_opt(b, known, depth + 1),
            MatchArmBody::Expr(e) => quick_cst_expr_type(e, known, depth + 1),
        };
        if let Some(t) = arm_ty {
            acc = Some(match acc {
                Some(prev) => prev.unify(&t),
                None => t,
            });
        }
    }
    acc
}

fn quick_cst_expr_type(
    expr: &Expr,
    known: &BTreeMap<String, HirType>,
    depth: usize,
) -> Option<HirType> {
    if depth >= MAX_RECURSION_DEPTH {
        return None;
    }
    match expr {
        Expr::Literal(lit, _) => Some(match lit {
            Literal::Int(_) => HirType::Int,
            Literal::Float(_) => HirType::Float,
            Literal::Duration(_) => HirType::Duration,
            Literal::Unit { unit, scale, .. } => HirType::Decimal {
                unit: unit.clone(),
                scale: *scale,
            },
            Literal::Str(_) => HirType::Str,
            Literal::Bool(_) => HirType::Bool,
        }),
        Expr::Ident { name, .. } => known.get(name).cloned(),
        Expr::FieldAccess { field, .. } => known.get(field).cloned(),
        Expr::Unary { op, expr, .. } => match op {
            UnaryOp::Not => Some(HirType::Bool),
            UnaryOp::Neg => {
                Some(quick_cst_expr_type(expr, known, depth + 1).unwrap_or(HirType::Int))
            }
        },
        Expr::Binary { op, lhs, rhs, .. } => match op {
            BinaryOp::And
            | BinaryOp::Or
            | BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => Some(HirType::Bool),
            BinaryOp::Add => {
                let lt = quick_cst_expr_type(lhs, known, depth + 1);
                let rt = quick_cst_expr_type(rhs, known, depth + 1);
                if matches!(lt, Some(HirType::Str)) || matches!(rt, Some(HirType::Str)) {
                    Some(HirType::Str)
                } else if matches!(lt, Some(HirType::Float)) || matches!(rt, Some(HirType::Float)) {
                    Some(HirType::Float)
                } else {
                    Some(HirType::Int)
                }
            }
            BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                let lt = quick_cst_expr_type(lhs, known, depth + 1);
                let rt = quick_cst_expr_type(rhs, known, depth + 1);
                if matches!(lt, Some(HirType::Float)) || matches!(rt, Some(HirType::Float)) {
                    Some(HirType::Float)
                } else {
                    Some(HirType::Int)
                }
            }
            BinaryOp::Range | BinaryOp::RangeInclusive => Some(HirType::Int),
        },
        Expr::Construct { type_name, .. } if !type_name.starts_with('.') => {
            Some(HirType::Named(type_name.clone(), Vec::new()))
        }
        Expr::ListLit { elements, .. } => {
            let elem = elements
                .first()
                .and_then(|e| quick_cst_expr_type(e, known, depth + 1))
                .unwrap_or(HirType::Int);
            Some(HirType::List(Box::new(elem)))
        }
        Expr::When(w) => quick_cst_when_type(w, known, depth + 1),
        Expr::Match(m) => quick_cst_match_type(m, known, depth + 1),
        Expr::Try { expr, .. } => {
            let inner = quick_cst_expr_type(expr, known, depth + 1);
            match inner {
                Some(HirType::Named(ref n, ref args))
                    if (n == "Outcome" || n == "Result") && !args.is_empty() =>
                {
                    Some(args[0].clone())
                }
                other => other,
            }
        }
        _ => None,
    }
}

fn infer_cst_block_tail_hir_type_opt(
    block: &Block,
    known: &BTreeMap<String, HirType>,
    depth: usize,
) -> Option<HirType> {
    if depth >= MAX_RECURSION_DEPTH {
        return None;
    }
    match block.stmts.last() {
        Some(Stmt::Expr(e)) => quick_cst_expr_type(e, known, depth + 1),
        Some(Stmt::When(w)) => quick_cst_when_type(w, known, depth + 1),
        Some(Stmt::Match(m)) => quick_cst_match_type(m, known, depth + 1),
        _ => None,
    }
}

/// Infers a concrete return `HirType` from the tail expression of a CST block using known variable/field types.
pub(super) fn infer_cst_block_tail_hir_type(
    block: &Block,
    known: &BTreeMap<String, HirType>,
) -> HirType {
    infer_cst_block_tail_hir_type_opt(block, known, 0).unwrap_or(HirType::Unit)
}

fn collect_usage_hints_when(
    w: &WhenExpr,
    hints: &mut BTreeMap<String, (HirType, u8)>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    if let Some(target) = extract_usage_target(&w.cond) {
        record_type_hint(hints, target, HirType::Bool, 2);
    }
    collect_usage_hints_expr(&w.cond, hints, depth + 1);
    collect_usage_hints_block(&w.then_block, hints, depth + 1);
    if let Some(branch) = &w.else_branch {
        match branch.as_ref() {
            ElseBranch::ElseBlock(b) => collect_usage_hints_block(b, hints, depth + 1),
            ElseBranch::ElseWhen(nested) => collect_usage_hints_when(nested, hints, depth + 1),
        }
    }
}

fn collect_usage_hints_match(
    m: &MatchExpr,
    hints: &mut BTreeMap<String, (HirType, u8)>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    if let Some(target) = extract_usage_target(&m.scrutinee) {
        for arm in &m.arms {
            if let Pattern::Literal(lit, _) = &arm.pattern {
                let lit_ty = match lit {
                    Literal::Int(_) => HirType::Int,
                    Literal::Float(_) => HirType::Float,
                    Literal::Duration(_) => HirType::Duration,
                    Literal::Unit { unit, scale, .. } => HirType::Decimal {
                        unit: unit.clone(),
                        scale: *scale,
                    },
                    Literal::Str(_) => HirType::Str,
                    Literal::Bool(_) => HirType::Bool,
                };
                record_type_hint(hints, target, lit_ty, 2);
            }
        }
    }
    collect_usage_hints_expr(&m.scrutinee, hints, depth + 1);
    for arm in &m.arms {
        match &arm.body {
            MatchArmBody::Block(b) => collect_usage_hints_block(b, hints, depth + 1),
            MatchArmBody::Expr(e) => collect_usage_hints_expr(e, hints, depth + 1),
        }
    }
}

fn collect_usage_hints_expr(
    expr: &Expr,
    hints: &mut BTreeMap<String, (HirType, u8)>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    let empty_known: BTreeMap<String, HirType> = BTreeMap::new();
    match expr {
        Expr::Unary { op, expr, .. } => {
            if let Some(target) = extract_usage_target(expr) {
                match op {
                    UnaryOp::Not => record_type_hint(hints, target, HirType::Bool, 2),
                    UnaryOp::Neg => record_type_hint(hints, target, HirType::Int, 2),
                }
            }
            collect_usage_hints_expr(expr, hints, depth + 1);
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let lt = quick_cst_expr_type(lhs, &empty_known, depth + 1);
            let rt = quick_cst_expr_type(rhs, &empty_known, depth + 1);
            match op {
                BinaryOp::And | BinaryOp::Or => {
                    if let Some(t) = extract_usage_target(lhs) {
                        record_type_hint(hints, t, HirType::Bool, 2);
                    }
                    if let Some(t) = extract_usage_target(rhs) {
                        record_type_hint(hints, t, HirType::Bool, 2);
                    }
                }
                BinaryOp::Add => {
                    let inferred =
                        if matches!(lt, Some(HirType::Str)) || matches!(rt, Some(HirType::Str)) {
                            HirType::Str
                        } else if matches!(lt, Some(HirType::Float))
                            || matches!(rt, Some(HirType::Float))
                        {
                            HirType::Float
                        } else {
                            HirType::Int
                        };
                    if let Some(t) = extract_usage_target(lhs) {
                        record_type_hint(hints, t, inferred.clone(), 2);
                    }
                    if let Some(t) = extract_usage_target(rhs) {
                        record_type_hint(hints, t, inferred, 2);
                    }
                }
                BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Rem
                | BinaryOp::Range
                | BinaryOp::RangeInclusive => {
                    let inferred = if matches!(lt, Some(HirType::Float))
                        || matches!(rt, Some(HirType::Float))
                    {
                        HirType::Float
                    } else {
                        HirType::Int
                    };
                    if let Some(t) = extract_usage_target(lhs) {
                        record_type_hint(hints, t, inferred.clone(), 2);
                    }
                    if let Some(t) = extract_usage_target(rhs) {
                        record_type_hint(hints, t, inferred, 2);
                    }
                }
                BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                    let inferred = if matches!(lt, Some(HirType::Float))
                        || matches!(rt, Some(HirType::Float))
                    {
                        HirType::Float
                    } else if matches!(lt, Some(HirType::Duration))
                        || matches!(rt, Some(HirType::Duration))
                    {
                        HirType::Duration
                    } else if matches!(lt, Some(HirType::Str)) || matches!(rt, Some(HirType::Str)) {
                        HirType::Str
                    } else {
                        HirType::Int
                    };
                    if let Some(t) = extract_usage_target(lhs) {
                        record_type_hint(hints, t, inferred.clone(), 2);
                    }
                    if let Some(t) = extract_usage_target(rhs) {
                        record_type_hint(hints, t, inferred, 2);
                    }
                }
                BinaryOp::Eq | BinaryOp::Ne => {
                    if let (Some(l_ty), Some(r_target)) = (&lt, extract_usage_target(rhs)) {
                        record_type_hint(hints, r_target, l_ty.clone(), 2);
                    }
                    if let (Some(r_ty), Some(l_target)) = (&rt, extract_usage_target(lhs)) {
                        record_type_hint(hints, l_target, r_ty.clone(), 2);
                    }
                    if lt.is_none() && rt.is_none() {
                        if let Some(t) = extract_usage_target(lhs) {
                            record_type_hint(hints, t, HirType::Int, 1);
                        }
                        if let Some(t) = extract_usage_target(rhs) {
                            record_type_hint(hints, t, HirType::Int, 1);
                        }
                    }
                }
            }
            collect_usage_hints_expr(lhs, hints, depth + 1);
            collect_usage_hints_expr(rhs, hints, depth + 1);
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            ..
        } => {
            if let Some(target) = extract_usage_target(receiver) {
                let first_arg_is_str = args.first().is_some_and(|arg| {
                    let e = match arg {
                        CallArg::Positional(e) => e,
                        CallArg::Named { value, .. } => value,
                    };
                    matches!(
                        quick_cst_expr_type(e, &empty_known, depth + 1),
                        Some(HirType::Str)
                    )
                });
                match method.as_str() {
                    "starts_with" | "ends_with" | "trim" | "to_uppercase" | "to_lowercase"
                    | "split" | "chars" | "bytes" => {
                        record_type_hint(hints, target, HirType::Str, 2);
                    }
                    "contains" if first_arg_is_str => {
                        record_type_hint(hints, target, HirType::Str, 2);
                    }
                    "len" | "is_empty" => {
                        record_type_hint(hints, target, HirType::Str, 1);
                    }
                    _ => {}
                }
            }
            collect_usage_hints_expr(receiver, hints, depth + 1);
            for arg in args {
                match arg {
                    CallArg::Positional(e) => collect_usage_hints_expr(e, hints, depth + 1),
                    CallArg::Named { value, .. } => {
                        collect_usage_hints_expr(value, hints, depth + 1)
                    }
                }
            }
        }
        Expr::Construct { args, .. } => {
            for arg in args {
                match arg {
                    CallArg::Positional(e) => collect_usage_hints_expr(e, hints, depth + 1),
                    CallArg::Named { name, value, .. } => {
                        if let Some(v_ty) = quick_cst_expr_type(value, &empty_known, depth + 1) {
                            record_type_hint(hints, name, v_ty, 2);
                        }
                        collect_usage_hints_expr(value, hints, depth + 1);
                    }
                }
            }
        }
        Expr::Call { args, .. } => {
            for arg in args {
                match arg {
                    CallArg::Positional(e) => collect_usage_hints_expr(e, hints, depth + 1),
                    CallArg::Named { value, .. } => {
                        collect_usage_hints_expr(value, hints, depth + 1)
                    }
                }
            }
        }
        Expr::IndirectCall { callee, args, .. } => {
            collect_usage_hints_expr(callee, hints, depth + 1);
            for arg in args {
                match arg {
                    CallArg::Positional(e) => collect_usage_hints_expr(e, hints, depth + 1),
                    CallArg::Named { value, .. } => {
                        collect_usage_hints_expr(value, hints, depth + 1)
                    }
                }
            }
        }
        Expr::Lambda { .. } => {}
        Expr::FieldAccess { receiver, .. } => {
            collect_usage_hints_expr(receiver, hints, depth + 1);
        }
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            collect_usage_hints_expr(target, hints, depth + 1);
            if let Some(idx_target) = extract_usage_target(index) {
                record_type_hint(hints, idx_target, HirType::Int, 1);
            }
            collect_usage_hints_expr(index, hints, depth + 1);
            for extra in extra_indices {
                if let Some(idx_target) = extract_usage_target(extra) {
                    record_type_hint(hints, idx_target, HirType::Int, 1);
                }
                collect_usage_hints_expr(extra, hints, depth + 1);
            }
        }
        Expr::ListLit { elements, .. } | Expr::SetLit { elements, .. } => {
            for el in elements {
                collect_usage_hints_expr(el, hints, depth + 1);
            }
        }
        Expr::MapLit { entries, .. } => {
            for (k, v) in entries {
                collect_usage_hints_expr(k, hints, depth + 1);
                collect_usage_hints_expr(v, hints, depth + 1);
            }
        }
        Expr::When(w) => collect_usage_hints_when(w, hints, depth + 1),
        Expr::Match(m) => collect_usage_hints_match(m, hints, depth + 1),
        Expr::IncompleteMemberAccess { base, .. } | Expr::Try { expr: base, .. } => {
            collect_usage_hints_expr(base, hints, depth + 1);
        }
        Expr::Literal(_, _)
        | Expr::Wildcard(_)
        | Expr::Ident { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::IncompleteLeadingDotVariant { .. } => {}
    }
}

fn collect_usage_hints_block(
    block: &Block,
    hints: &mut BTreeMap<String, (HirType, u8)>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    let empty_known: BTreeMap<String, HirType> = BTreeMap::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Bind(b) => {
                collect_usage_hints_expr(&b.value, hints, depth + 1);
            }
            Stmt::Check {
                cond,
                within,
                else_block,
                ..
            } => {
                if let Some(target) = extract_usage_target(cond) {
                    record_type_hint(hints, target, HirType::Bool, 2);
                }
                collect_usage_hints_expr(cond, hints, depth + 1);
                if let Some(w) = within {
                    collect_usage_hints_expr(w, hints, depth + 1);
                }
                collect_usage_hints_block(else_block, hints, depth + 1);
            }
            Stmt::For {
                iter,
                step,
                within,
                body,
                ..
            } => {
                collect_usage_hints_expr(iter, hints, depth + 1);
                if let Some(s) = step {
                    collect_usage_hints_expr(s, hints, depth + 1);
                }
                if let Some(w) = within {
                    collect_usage_hints_expr(w, hints, depth + 1);
                }
                collect_usage_hints_block(body, hints, depth + 1);
            }
            Stmt::When(w) => collect_usage_hints_when(w, hints, depth + 1),
            Stmt::Match(m) => collect_usage_hints_match(m, hints, depth + 1),
            Stmt::StateTransition {
                target, op, value, ..
            } => {
                match op {
                    TransitionOp::AddAssign | TransitionOp::SubAssign => {
                        if let Some(t) = extract_usage_target(target) {
                            record_type_hint(hints, t, HirType::Int, 2);
                        }
                        if let Some(v) = extract_usage_target(value) {
                            record_type_hint(hints, v, HirType::Int, 2);
                        }
                    }
                    TransitionOp::Assign => {
                        if let (Some(t), Some(v_ty)) = (
                            extract_usage_target(target),
                            quick_cst_expr_type(value, &empty_known, depth + 1),
                        ) {
                            record_type_hint(hints, t, v_ty, 2);
                        }
                    }
                }
                collect_usage_hints_expr(target, hints, depth + 1);
                collect_usage_hints_expr(value, hints, depth + 1);
            }
            Stmt::Expr(e) => collect_usage_hints_expr(e, hints, depth + 1),
        }
    }
}

/// Parses a `CstFnDecl.body_src` string into a CST `Block` when `CstFnDecl.body` is empty.
pub(super) fn parse_fn_body_block_fallback(body_src: &str) -> Option<Block> {
    let trimmed = body_src.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .map(str::trim)
        .unwrap_or(trimmed);
    if inner.is_empty() {
        return None;
    }
    let wrapper = format!("decide __p1_infer_body() {{ {inner} }}");
    let lex_out = crate::unified_lexer::lex(&wrapper);
    if !lex_out.diagnostics.is_empty() {
        return None;
    }
    let cst = crate::unified_cst::parse(&lex_out.tokens);
    if !cst.diagnostics.is_empty() {
        return None;
    }
    match cst.items.into_iter().next() {
        Some(CstItem::Decide(d)) => Some(d.body),
        _ => None,
    }
}

/// Collects module-wide field/variable type hints from all invariants, functions, and `decide` blocks.
pub(super) fn collect_module_field_hints(items: &[CstItem]) -> BTreeMap<String, HirType> {
    let mut raw: BTreeMap<String, (HirType, u8)> = BTreeMap::new();
    for item in items {
        match item {
            CstItem::Invariant(inv) => {
                collect_usage_hints_block(&inv.body, &mut raw, 0);
            }
            CstItem::Decide(d) => {
                if let Some(w) = &d.within {
                    collect_usage_hints_expr(w, &mut raw, 0);
                }
                collect_usage_hints_block(&d.body, &mut raw, 0);
            }
            CstItem::Fn(f) => {
                if !f.body.stmts.is_empty() {
                    collect_usage_hints_block(&f.body, &mut raw, 0);
                } else if let Some(parsed) = parse_fn_body_block_fallback(&f.body_src) {
                    collect_usage_hints_block(&parsed, &mut raw, 0);
                }
            }
            CstItem::TopBind(b) => {
                collect_usage_hints_expr(&b.value, &mut raw, 0);
            }
            CstItem::Unit(_) | CstItem::Port(_) | CstItem::Type(_) => {}
        }
    }
    raw.into_iter().map(|(k, (ty, _))| (k, ty)).collect()
}

/// Collects parameter type hints from a function/`decide` body (falling back to module-wide hints).
pub(super) fn infer_block_param_hints(
    block: &Block,
    within: Option<&Expr>,
    module_hints: &BTreeMap<String, HirType>,
) -> BTreeMap<String, HirType> {
    let mut raw: BTreeMap<String, (HirType, u8)> = BTreeMap::new();
    if let Some(w) = within {
        collect_usage_hints_expr(w, &mut raw, 0);
    }
    collect_usage_hints_block(block, &mut raw, 0);
    let mut merged: BTreeMap<String, HirType> = module_hints.clone();
    for (k, (ty, _)) in raw {
        merged.insert(k, ty);
    }
    merged
}

/// Resolves an omitted/inferred parameter or field type from collected hints, defaulting to `HirType::Int`.
pub(super) fn infer_omitted_hir_type(name: &str, hints: &BTreeMap<String, HirType>) -> HirType {
    hints.get(name).cloned().unwrap_or(HirType::Int)
}

fn hir_type_to_core_type(ty: &HirType) -> crate::Type {
    match ty {
        HirType::Int | HirType::Float | HirType::Duration | HirType::Decimal { .. } => {
            crate::Type::Int
        }
        HirType::Bool => crate::Type::Bool,
        HirType::Str => crate::Type::Named("Str".to_string()),
        HirType::Unit => crate::Type::Named("Unit".to_string()),
        HirType::Never => crate::Type::Named("Never".to_string()),
        HirType::List(elem) => crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![hir_type_to_core_type(elem)],
        },
        HirType::Set(elem) => crate::Type::Generic {
            name: "BTreeSet".to_string(),
            args: vec![hir_type_to_core_type(elem)],
        },
        HirType::Map(k, v) => crate::Type::Generic {
            name: "BTreeMap".to_string(),
            args: vec![hir_type_to_core_type(k), hir_type_to_core_type(v)],
        },
        HirType::Fn { params, ret } => crate::Type::Fn {
            params: params.iter().map(hir_type_to_core_type).collect(),
            ret: Box::new(hir_type_to_core_type(ret)),
        },
        HirType::Named(name, args) if args.is_empty() => crate::Type::Named(name.clone()),
        HirType::Named(name, args) => crate::Type::Generic {
            name: name.clone(),
            args: args.iter().map(hir_type_to_core_type).collect(),
        },
        HirType::Unknown => crate::Type::Int,
    }
}

fn hir_type_to_surface_str(ty: &HirType) -> String {
    match ty {
        HirType::Unit => "Unit".to_string(),
        HirType::Never => "Never".to_string(),
        HirType::Bool => "Bool".to_string(),
        HirType::Int => "Int".to_string(),
        HirType::Float => "Float".to_string(),
        HirType::Str => "Str".to_string(),
        HirType::Duration => "Duration".to_string(),
        HirType::Decimal { .. } => "Decimal".to_string(),
        HirType::List(elem) => format!("List<{}>", hir_type_to_surface_str(elem)),
        HirType::Set(elem) => format!("Set<{}>", hir_type_to_surface_str(elem)),
        HirType::Map(k, v) => format!(
            "Map<{}, {}>",
            hir_type_to_surface_str(k),
            hir_type_to_surface_str(v)
        ),
        HirType::Fn { params, ret } => format!(
            "Fn({}) -> {}",
            params
                .iter()
                .map(hir_type_to_surface_str)
                .collect::<Vec<_>>()
                .join(", "),
            hir_type_to_surface_str(ret)
        ),
        HirType::Named(n, args) if args.is_empty() => n.clone(),
        HirType::Named(n, args) => {
            let rendered: Vec<String> = args.iter().map(hir_type_to_surface_str).collect();
            format!("{}<{}>", n, rendered.join(", "))
        }
        HirType::Unknown => "Int".to_string(),
    }
}

fn collect_check_else_variants_when(w: &WhenExpr, out: &mut Vec<String>, depth: usize) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    collect_check_else_variants_block(&w.then_block, out, depth + 1);
    if let Some(branch) = &w.else_branch {
        match branch.as_ref() {
            ElseBranch::ElseBlock(b) => collect_check_else_variants_block(b, out, depth + 1),
            ElseBranch::ElseWhen(nested) => {
                collect_check_else_variants_when(nested, out, depth + 1)
            }
        }
    }
}

fn collect_check_else_variants_match(m: &MatchExpr, out: &mut Vec<String>, depth: usize) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    for arm in &m.arms {
        if let MatchArmBody::Block(b) = &arm.body {
            collect_check_else_variants_block(b, out, depth + 1);
        }
    }
}

/// Collects all `.Variant` names appearing in `check ... else .Variant(...)` guards within a block.
pub(super) fn collect_check_else_variants_block(
    block: &Block,
    out: &mut Vec<String>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    for stmt in &block.stmts {
        match stmt {
            Stmt::Check { else_block, .. } => {
                if let Some((variant_name, _)) = extract_leading_dot_check_variant(else_block) {
                    out.push(variant_name.trim_start_matches('.').to_string());
                } else {
                    collect_check_else_variants_block(else_block, out, depth + 1);
                }
            }
            Stmt::When(w) | Stmt::Expr(Expr::When(w)) => {
                collect_check_else_variants_when(w, out, depth + 1);
            }
            Stmt::Match(m) | Stmt::Expr(Expr::Match(m)) => {
                collect_check_else_variants_match(m, out, depth + 1);
            }
            Stmt::For { body, .. } => {
                collect_check_else_variants_block(body, out, depth + 1);
            }
            _ => {}
        }
    }
}

/// Returns whether a CST block contains at least one `check ... else .Variant(...)` early-exit guard.
pub(super) fn block_has_check_else_variant(block: &Block, depth: usize) -> bool {
    let mut variants = Vec::new();
    collect_check_else_variants_block(block, &mut variants, depth);
    !variants.is_empty()
}

fn expr_collect_try_callees(expr: &Expr, callees: &mut Vec<String>, depth: usize) -> bool {
    if depth >= MAX_RECURSION_DEPTH {
        return false;
    }
    match expr {
        Expr::Try { expr: inner, .. } => {
            if let Expr::Call { callee, .. } = inner.as_ref() {
                callees.push(callee.clone());
            }
            let _ = expr_collect_try_callees(inner, callees, depth + 1);
            true
        }
        Expr::Unary { expr: inner, .. }
        | Expr::FieldAccess {
            receiver: inner, ..
        }
        | Expr::IncompleteMemberAccess { base: inner, .. } => {
            expr_collect_try_callees(inner, callees, depth + 1)
        }
        Expr::Binary { lhs, rhs, .. } => {
            let l = expr_collect_try_callees(lhs, callees, depth + 1);
            let r = expr_collect_try_callees(rhs, callees, depth + 1);
            l || r
        }
        Expr::Call { args, .. } | Expr::Construct { args, .. } => {
            let mut found = false;
            for arg in args {
                let e = match arg {
                    CallArg::Positional(e) => e,
                    CallArg::Named { value, .. } => value,
                };
                if expr_collect_try_callees(e, callees, depth + 1) {
                    found = true;
                }
            }
            found
        }
        Expr::MethodCall { receiver, args, .. } => {
            let mut found = expr_collect_try_callees(receiver, callees, depth + 1);
            for arg in args {
                let e = match arg {
                    CallArg::Positional(e) => e,
                    CallArg::Named { value, .. } => value,
                };
                if expr_collect_try_callees(e, callees, depth + 1) {
                    found = true;
                }
            }
            found
        }
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            let mut found = expr_collect_try_callees(target, callees, depth + 1)
                || expr_collect_try_callees(index, callees, depth + 1);
            for extra in extra_indices {
                if expr_collect_try_callees(extra, callees, depth + 1) {
                    found = true;
                }
            }
            found
        }
        Expr::ListLit { elements, .. } | Expr::SetLit { elements, .. } => {
            let mut found = false;
            for el in elements {
                if expr_collect_try_callees(el, callees, depth + 1) {
                    found = true;
                }
            }
            found
        }
        Expr::MapLit { entries, .. } => {
            let mut found = false;
            for (k, v) in entries {
                if expr_collect_try_callees(k, callees, depth + 1)
                    || expr_collect_try_callees(v, callees, depth + 1)
                {
                    found = true;
                }
            }
            found
        }
        Expr::When(w) => {
            let mut found = expr_collect_try_callees(&w.cond, callees, depth + 1)
                || block_collect_try_callees(&w.then_block, callees, depth + 1);
            if let Some(branch) = &w.else_branch {
                let eb = match branch.as_ref() {
                    ElseBranch::ElseBlock(b) => block_collect_try_callees(b, callees, depth + 1),
                    ElseBranch::ElseWhen(nested) => {
                        expr_collect_try_callees(&Expr::When(nested.clone()), callees, depth + 1)
                    }
                };
                found = found || eb;
            }
            found
        }
        Expr::Match(m) => {
            let mut found = expr_collect_try_callees(&m.scrutinee, callees, depth + 1);
            for arm in &m.arms {
                let ab = match &arm.body {
                    MatchArmBody::Block(b) => block_collect_try_callees(b, callees, depth + 1),
                    MatchArmBody::Expr(e) => expr_collect_try_callees(e, callees, depth + 1),
                };
                found = found || ab;
            }
            found
        }
        Expr::IndirectCall { callee, args, .. } => {
            let mut found = expr_collect_try_callees(callee, callees, depth + 1);
            for arg in args {
                let expr = match arg {
                    CallArg::Positional(expr) => expr,
                    CallArg::Named { value, .. } => value,
                };
                found |= expr_collect_try_callees(expr, callees, depth + 1);
            }
            found
        }
        Expr::Lambda { body, .. } => expr_collect_try_callees(body, callees, depth + 1),
        Expr::Literal(_, _)
        | Expr::Wildcard(_)
        | Expr::Ident { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::IncompleteLeadingDotVariant { .. } => false,
    }
}

fn block_collect_try_callees(block: &Block, callees: &mut Vec<String>, depth: usize) -> bool {
    if depth >= MAX_RECURSION_DEPTH {
        return false;
    }
    let mut found = false;
    for stmt in &block.stmts {
        let hit = match stmt {
            Stmt::Bind(b) => expr_collect_try_callees(&b.value, callees, depth + 1),
            Stmt::Check {
                cond,
                within,
                else_block,
                ..
            } => {
                let mut h = expr_collect_try_callees(cond, callees, depth + 1);
                if let Some(w) = within {
                    h = expr_collect_try_callees(w, callees, depth + 1) || h;
                }
                block_collect_try_callees(else_block, callees, depth + 1) || h
            }
            Stmt::For {
                iter,
                step,
                within,
                body,
                ..
            } => {
                let mut h = expr_collect_try_callees(iter, callees, depth + 1);
                if let Some(s) = step {
                    h = expr_collect_try_callees(s, callees, depth + 1) || h;
                }
                if let Some(w) = within {
                    h = expr_collect_try_callees(w, callees, depth + 1) || h;
                }
                block_collect_try_callees(body, callees, depth + 1) || h
            }
            Stmt::When(w) => expr_collect_try_callees(&Expr::When(w.clone()), callees, depth + 1),
            Stmt::Match(m) => expr_collect_try_callees(&Expr::Match(m.clone()), callees, depth + 1),
            Stmt::StateTransition { target, value, .. } => {
                let l = expr_collect_try_callees(target, callees, depth + 1);
                let r = expr_collect_try_callees(value, callees, depth + 1);
                l || r
            }
            Stmt::Expr(e) => expr_collect_try_callees(e, callees, depth + 1),
        };
        if hit {
            found = true;
        }
    }
    found
}

/// Collects all declared enum names and variant lists from a CST program.
pub(super) fn collect_declared_enums(items: &[CstItem]) -> Vec<(String, Vec<String>)> {
    let mut enums = Vec::new();
    for item in items {
        if let CstItem::Type(t) = item
            && !t.variants.is_empty()
        {
            enums.push((t.name.clone(), t.variants.clone()));
        }
    }
    enums
}

/// Resolves the error `HirType` for a function containing `check ... else .Variant(...)` guards.
pub(super) fn resolve_check_error_hir_type(
    block: &Block,
    declared_enums: &[(String, Vec<String>)],
) -> HirType {
    let mut variants = Vec::new();
    collect_check_else_variants_block(block, &mut variants, 0);
    if !variants.is_empty() {
        for (enum_name, enum_variants) in declared_enums {
            if variants
                .iter()
                .all(|v| enum_variants.iter().any(|ev| ev == v))
            {
                return HirType::Named(enum_name.clone(), Vec::new());
            }
        }
        for (enum_name, enum_variants) in declared_enums {
            if variants
                .iter()
                .any(|v| enum_variants.iter().any(|ev| ev == v))
            {
                return HirType::Named(enum_name.clone(), Vec::new());
            }
        }
    }
    HirType::Str
}

/// Returns whether a `HirType` is already `Outcome<...>`.
pub(super) fn is_outcome_hir_type(ty: &HirType) -> bool {
    matches!(ty, HirType::Named(name, _) if name == "Outcome")
}

fn is_outcome_core_type(ty: &crate::Type) -> bool {
    matches!(
        ty,
        crate::Type::Named(name) | crate::Type::Generic { name, .. } if name == "Outcome"
    )
}

fn is_already_outcome_core_expr(expr: &crate::Expr) -> bool {
    match expr {
        crate::Expr::Call { name, .. } => matches!(
            name.as_str(),
            "Ok" | "Outcome::Ok" | "Fail" | "Outcome::Fail"
        ),
        crate::Expr::EnumVariant { variant, .. } => matches!(variant.as_str(), "Ok" | "Fail"),
        crate::Expr::RecordLit { type_name, .. } => matches!(
            type_name.as_str(),
            "Ok" | "Outcome::Ok" | "Fail" | "Outcome::Fail"
        ),
        _ => false,
    }
}

/// Implicitly wraps a plain tail expression in `Outcome::Ok(...)` when a function uses `check ... else .Variant(...)`.
fn lift_core_block_tail_to_outcome(block: &mut crate::Block) {
    if let Some(tail_expr) = block.tail.take() {
        if is_already_outcome_core_expr(&tail_expr) {
            block.tail = Some(tail_expr);
        } else {
            block.tail = Some(Box::new(crate::Expr::Call {
                name: "Outcome::Ok".to_string(),
                args: vec![*tail_expr],
            }));
        }
    }
}

/// Resolves a `bind std.<mod>` or `bind std.<mod>.<Sym>` path to its canonical static module name.
fn resolve_canonical_std_module(bind_path: &str) -> Option<&'static str> {
    let mut segs = bind_path.trim().split('.');
    if segs.next()? != "std" {
        return None;
    }
    let mod_seg = segs.next()?;
    if mod_seg.is_empty()
        || !mod_seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let candidate = format!("std.{mod_seg}");
    crate::std_prelude_registry::CANONICAL_STD_MODULES
        .iter()
        .chain(crate::std_prelude_registry::HELPER_STD_MODULES.iter())
        .chain(crate::std_prelude_registry::CORE_KERNEL_STD_MODULES.iter())
        .copied()
        .find(|&m| m == candidate.as_str())
}

/// Merges non-conflicting records, enums, ports (effects), and functions from an embedded
/// `std/*.gift` program into `target`, preserving all user-defined declarations.
fn merge_std_program_non_conflicting(target: &mut crate::Program, std_prog: crate::Program) {
    let mut existing_records: BTreeSet<String> =
        target.records.iter().map(|r| r.name.clone()).collect();
    for rec in std_prog.records {
        if existing_records.insert(rec.name.clone()) {
            target.records.push(rec);
        }
    }

    let mut existing_enums: BTreeSet<String> =
        target.enums.iter().map(|e| e.name.clone()).collect();
    for en in std_prog.enums {
        if existing_enums.insert(en.name.clone()) {
            target.enums.push(en);
        }
    }

    let mut existing_effects: BTreeSet<String> =
        target.effects.iter().map(|eff| eff.name.clone()).collect();
    for eff in std_prog.effects {
        if existing_effects.insert(eff.name.clone()) {
            target.effects.push(eff);
        }
    }

    let mut existing_spec_decls: BTreeSet<String> =
        target.spec_decls.iter().map(|s| s.name.clone()).collect();
    for spec in std_prog.spec_decls {
        if existing_spec_decls.insert(spec.name.clone()) {
            target.spec_decls.push(spec);
        }
    }

    let mut referenced_fns: BTreeSet<String> = BTreeSet::new();
    for f in &target.functions {
        collect_called_fn_names_block(&f.body, &mut referenced_fns);
    }
    for rec in &target.records {
        for field in &rec.fields {
            if let Some(default_expr) = &field.default {
                collect_called_fn_names_expr(default_expr, &mut referenced_fns);
            }
        }
        for method in &rec.methods {
            collect_called_fn_names_block(&method.body, &mut referenced_fns);
        }
        for inv in &rec.invariants {
            collect_called_fn_names_expr(&inv.expr, &mut referenced_fns);
            if let Some(proof_body) = &inv.proof_body {
                collect_called_fn_names_block(proof_body, &mut referenced_fns);
            }
        }
    }
    let mut existing_fns: BTreeSet<String> =
        target.functions.iter().map(|f| f.name.clone()).collect();
    let mut remaining = std_prog.functions;
    loop {
        let mut progressed = false;
        let mut next_remaining = Vec::new();
        for func in remaining {
            if referenced_fns.contains(&func.name) && existing_fns.insert(func.name.clone()) {
                collect_called_fn_names_block(&func.body, &mut referenced_fns);
                target.functions.push(func);
                progressed = true;
            } else {
                next_remaining.push(func);
            }
        }
        remaining = next_remaining;
        if !progressed {
            break;
        }
    }
}

fn collect_called_fn_names_block(block: &crate::Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        match stmt {
            crate::Stmt::Let { value, .. }
            | crate::Stmt::Var { value, .. }
            | crate::Stmt::Assign { value, .. }
            | crate::Stmt::Return { value, .. }
            | crate::Stmt::Expr { expr: value, .. } => {
                collect_called_fn_names_expr(value, out);
            }
            crate::Stmt::For {
                start, end, body, ..
            } => {
                collect_called_fn_names_expr(start, out);
                collect_called_fn_names_expr(end, out);
                collect_called_fn_names_block(body, out);
            }
        }
    }
    if let Some(tail) = &block.tail {
        collect_called_fn_names_expr(tail, out);
    }
}

fn collect_called_fn_names_expr(expr: &crate::Expr, out: &mut BTreeSet<String>) {
    match expr {
        crate::Expr::Call { name, args } => {
            out.insert(name.clone());
            if let Some(short) = name.rsplit('.').next() {
                out.insert(short.to_string());
            }
            for a in args {
                collect_called_fn_names_expr(a, out);
            }
        }
        crate::Expr::BinOp { lhs, rhs, .. } => {
            collect_called_fn_names_expr(lhs, out);
            collect_called_fn_names_expr(rhs, out);
        }
        crate::Expr::UnaryNeg(inner)
        | crate::Expr::UnaryNot(inner)
        | crate::Expr::FieldAccess { target: inner, .. } => {
            collect_called_fn_names_expr(inner, out);
        }
        crate::Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_called_fn_names_expr(cond, out);
            collect_called_fn_names_expr(then_expr, out);
            collect_called_fn_names_expr(else_expr, out);
        }
        crate::Expr::Match { scrutinee, arms } => {
            collect_called_fn_names_expr(scrutinee, out);
            for arm in arms {
                collect_called_fn_names_expr(&arm.body, out);
            }
        }
        crate::Expr::Block(b) => collect_called_fn_names_block(b, out),
        crate::Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                collect_called_fn_names_expr(v, out);
            }
        }
        crate::Expr::Perform { args, .. } => {
            for a in args {
                collect_called_fn_names_expr(a, out);
            }
        }
        crate::Expr::IntLit(_)
        | crate::Expr::DecimalLit { .. }
        | crate::Expr::DurationLit { .. }
        | crate::Expr::BoolLit(_)
        | crate::Expr::StrLit(_)
        | crate::Expr::Var(_)
        | crate::Expr::EnumVariant { .. } => {}
    }
}

/// Directly lowers a P-1 `CstProgram` into canonical `crate::Program` IR while preserving
/// exact structured diagnostics and full source spans.
pub fn lower_cst_to_program_structured(
    cst: &CstProgram,
) -> Result<crate::Program, Vec<crate::FrontendDiag>> {
    let mut visited_std: BTreeSet<&'static str> = BTreeSet::new();
    lower_cst_to_program_with_visited(cst, &mut visited_std)
}

/// Directly lowers a P-1 `CstProgram` into canonical `crate::Program` IR (records, enums, functions, effects, and state-machine invariants).
pub fn lower_cst_to_program(cst: &CstProgram) -> Result<crate::Program, Vec<String>> {
    lower_cst_to_program_structured(cst)
        .map_err(|diags| diags.iter().map(format_frontend_diag).collect())
}

fn lower_cst_fn_decl_to_core(
    f: &CstFnDecl,
    receiver_type: Option<&str>,
    module_field_hints: &BTreeMap<String, HirType>,
    declared_enums: &BTreeMap<String, Vec<String>>,
    fn_error_types: &mut BTreeMap<String, HirType>,
    lower_ctx: &mut CoreLowerCtx,
) -> Result<crate::FnDecl, crate::FrontendDiag> {
    let span = to_core_span(f.span);
    let parsed_fallback = if f.body.stmts.is_empty() {
        parse_fn_body_block_fallback(&f.body_src)
    } else {
        None
    };
    let body_cst_ref = if !f.body.stmts.is_empty() {
        Some(&f.body)
    } else {
        parsed_fallback.as_ref()
    };
    let param_hints = body_cst_ref
        .map(|blk| infer_block_param_hints(blk, None, module_field_hints))
        .unwrap_or_else(|| module_field_hints.clone());

    let mut param_env = module_field_hints.clone();
    let mut resolved_param_pairs: Vec<(String, String)> = Vec::with_capacity(f.params.len());
    let mut params = Vec::with_capacity(f.params.len());
    for (pname, pty) in &f.params {
        let (hir_ty, core_ty, surface_ty) = if is_omitted_type_str(pty) {
            if pname == "self"
                && let Some(owner) = receiver_type
            {
                (
                    HirType::Named(owner.to_string(), Vec::new()),
                    crate::Type::Named(owner.to_string()),
                    owner.to_string(),
                )
            } else {
                let inferred = infer_omitted_hir_type(pname, &param_hints);
                let core = hir_type_to_core_type(&inferred);
                let surface = hir_type_to_surface_str(&inferred);
                (inferred, core, surface)
            }
        } else {
            (
                parse_hir_type_str(pty),
                parse_core_type_str(pty),
                pty.clone(),
            )
        };
        param_env.insert(pname.clone(), hir_ty);
        resolved_param_pairs.push((pname.clone(), surface_ty));
        params.push(crate::Param {
            name: pname.clone(),
            ty: core_ty,
            span,
        });
    }

    let has_check_variant = body_cst_ref.is_some_and(|blk| block_has_check_else_variant(blk, 0));
    let mut try_callees = Vec::new();
    let has_try =
        body_cst_ref.is_some_and(|blk| block_collect_try_callees(blk, &mut try_callees, 0));
    let base_ret_ty = match f.ret_type.as_deref() {
        Some(rt) if !is_omitted_type_str(rt) => Some(parse_core_type_str(rt)),
        _ => None,
    };
    let needs_outcome_lift = has_check_variant || has_try;
    let mut inferred_err_hir: Option<HirType> = None;
    let ret_ty = if needs_outcome_lift {
        match base_ret_ty {
            Some(existing) if is_outcome_core_type(&existing) => existing,
            other => {
                let ok_ty = other.unwrap_or_else(|| {
                    body_cst_ref
                        .map(|blk| {
                            hir_type_to_core_type(&infer_cst_block_tail_hir_type(blk, &param_env))
                        })
                        .unwrap_or_else(|| crate::Type::Named("Unit".to_string()))
                });
                let mut err_hir = if has_check_variant {
                    body_cst_ref
                        .map(|blk| resolve_check_error_hir_type(blk, declared_enums))
                        .unwrap_or(HirType::Str)
                } else {
                    HirType::Str
                };
                if !has_check_variant && has_try {
                    for callee in &try_callees {
                        if let Some(callee_err) = fn_error_types.get(callee) {
                            err_hir = callee_err.clone();
                            break;
                        }
                    }
                }
                inferred_err_hir = Some(err_hir.clone());
                let err_ty = hir_type_to_core_type(&err_hir);
                crate::Type::Generic {
                    name: "Outcome".to_string(),
                    args: vec![ok_ty, err_ty],
                }
            }
        }
    } else if let Some(rt) = f.ret_type.as_deref() {
        if is_omitted_type_str(rt) {
            body_cst_ref
                .map(|blk| hir_type_to_core_type(&infer_cst_block_tail_hir_type(blk, &param_env)))
                .unwrap_or(crate::Type::Int)
        } else {
            parse_core_type_str(rt)
        }
    } else {
        body_cst_ref
            .map(|blk| hir_type_to_core_type(&infer_cst_block_tail_hir_type(blk, &param_env)))
            .unwrap_or_else(|| crate::Type::Named("Unit".to_string()))
    };
    if let Some(err_hir) = inferred_err_hir {
        fn_error_types.insert(f.name.clone(), err_hir);
    } else if let crate::Type::Generic { name, args } = &ret_ty
        && (name == "Outcome" || name == "Result")
        && args.len() == 2
    {
        let err_hir = match &args[1] {
            crate::Type::Named(n) if n == "Str" || n == "Text" || n == "String" => HirType::Str,
            crate::Type::Named(n) => HirType::Named(n.clone(), Vec::new()),
            _ => HirType::Str,
        };
        fn_error_types.insert(f.name.clone(), err_hir);
    }

    let effects: BTreeSet<String> = f.effects.iter().cloned().collect();
    lower_ctx.push_scope();
    for (pname, _) in &f.params {
        lower_ctx.bind_local(pname.clone());
    }
    let body_res = if !f.body.stmts.is_empty() {
        lower_cst_block_to_core(&f.body, 0, lower_ctx)
    } else {
        let ret_opt = f.ret_type.as_deref().filter(|rt| !is_omitted_type_str(rt));
        lower_fn_body_src(&resolved_param_pairs, ret_opt, &f.body_src, span, 0, lower_ctx)
    };
    lower_ctx.pop_scope();
    let mut body = body_res?;
    if needs_outcome_lift {
        lift_core_block_tail_to_outcome(&mut body);
    }

    Ok(crate::FnDecl {
        name: f.name.clone(),
        type_params: f.type_params.clone(),
        params,
        ret_ty,
        effects,
        body,
        span,
    })
}

fn lower_cst_to_program_with_visited(
    cst: &CstProgram,
    visited_std: &mut BTreeSet<&'static str>,
) -> Result<crate::Program, Vec<crate::FrontendDiag>> {
    if !cst.diagnostics.is_empty() {
        let errs = cst
            .diagnostics
            .iter()
            .map(|d| crate::FrontendDiag::new(d.code, d.message.clone(), to_core_span(d.span)))
            .collect();
        return Err(errs);
    }

    let module_field_hints = collect_module_field_hints(&cst.items);
    let declared_enums = collect_declared_enums(&cst.items);
    let mut fn_error_types: BTreeMap<String, HirType> = BTreeMap::new();
    let mut lower_ctx = CoreLowerCtx::new();

    let mut program = crate::Program::empty();
    let mut pending_std_mods: Vec<&'static str> = Vec::new();

    for item in &cst.items {
        match item {
            CstItem::Type(t) => {
                let span = to_core_span(t.span);
                if !t.variants.is_empty() {
                    let variant_payloads = t
                        .variant_payloads
                        .iter()
                        .map(|(vname, payload_strs)| {
                            let payload_tys = payload_strs
                                .iter()
                                .map(|raw| parse_variant_payload_type(raw))
                                .collect();
                            (vname.clone(), payload_tys)
                        })
                        .collect();
                    program.enums.push(crate::EnumDecl {
                        name: t.name.clone(),
                        variants: t.variants.clone(),
                        variant_payloads,
                        span,
                    });
                } else {
                    let mut field_default_map: BTreeMap<String, crate::Expr> = BTreeMap::new();
                    for (fname, default_expr) in &t.field_defaults {
                        let lowered_default = lower_cst_expr_to_core(default_expr, 0, &mut lower_ctx)
                            .map_err(|e| vec![e])?;
                        field_default_map.insert(fname.clone(), lowered_default);
                    }

                    let mut methods = Vec::with_capacity(t.methods.len());
                    for method in &t.methods {
                        methods.push(
                            lower_cst_fn_decl_to_core(
                                method,
                                Some(&t.name),
                                &module_field_hints,
                                &declared_enums,
                                &mut fn_error_types,
                                &mut lower_ctx,
                            )
                            .map_err(|e| vec![e])?,
                        );
                    }

                    let mut invariants = Vec::with_capacity(t.invariants.len());
                    for inv in &t.invariants {
                        let kind = match inv.kind {
                            InvariantKind::Always => crate::TypeInvariantKind::Always,
                            InvariantKind::Keep => crate::TypeInvariantKind::Keep,
                            InvariantKind::Never => crate::TypeInvariantKind::Never,
                        };
                        let expr = lower_cst_expr_to_core(&inv.predicate, 0, &mut lower_ctx)
                            .map_err(|e| vec![e])?;
                        let proof_body = match &inv.proof_body {
                            Some(blk) => Some(
                                lower_cst_block_to_core(blk, 0, &mut lower_ctx)
                                    .map_err(|e| vec![e])?,
                            ),
                            None => None,
                        };
                        invariants.push(crate::TypeInvariantDecl {
                            kind,
                            expr,
                            proof_by: inv.proof_by.clone(),
                            proof_body,
                            span: to_core_span(inv.span),
                        });
                    }

                    let fields = if !t.fields.is_empty() {
                        t.fields
                            .iter()
                            .map(|(fname, fty)| {
                                let resolved_ty = if is_omitted_type_str(fty) {
                                    hir_type_to_core_type(&infer_omitted_hir_type(
                                        fname,
                                        &module_field_hints,
                                    ))
                                } else {
                                    parse_core_type_str(fty)
                                };
                                crate::RecordField {
                                    name: fname.clone(),
                                    ty: resolved_ty,
                                    default: field_default_map.remove(fname),
                                    span,
                                }
                            })
                            .collect()
                    } else if let Some(target) = &t.alias_target {
                        vec![crate::RecordField {
                            name: "value".to_string(),
                            ty: parse_core_type_str(target),
                            default: field_default_map.remove("value"),
                            span,
                        }]
                    } else {
                        Vec::new()
                    };

                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields,
                        methods,
                        invariants,
                        is_unit: false,
                        span,
                    });
                }
            }
            CstItem::Fn(f) => {
                let lowered = lower_cst_fn_decl_to_core(
                    f,
                    None,
                    &module_field_hints,
                    &declared_enums,
                    &mut fn_error_types,
                    &mut lower_ctx,
                )
                .map_err(|e| vec![e])?;
                program.functions.push(lowered);
            }
            CstItem::Unit(u) => {
                let span = to_core_span(u.span);
                let mut fields = Vec::with_capacity(u.fields.len());
                for f in &u.fields {
                    let ty = if is_omitted_cst_type(&f.ty) {
                        hir_type_to_core_type(&infer_omitted_hir_type(&f.name, &module_field_hints))
                    } else {
                        lower_cst_type_to_core(&f.ty, 0).map_err(|e| vec![e])?
                    };
                    fields.push(crate::RecordField {
                        name: f.name.clone(),
                        ty,
                        default: None,
                        span: to_core_span(f.span),
                    });
                }
                program.records.push(crate::RecordDecl {
                    name: u.name.clone(),
                    fields,
                    methods: Vec::new(),
                    invariants: Vec::new(),
                    is_unit: true,
                    span,
                });
            }
            CstItem::Port(p) => {
                let span = to_core_span(p.span);
                let ops = if !p.methods.is_empty() {
                    let mut out = Vec::with_capacity(p.methods.len());
                    for method in &p.methods {
                        let mut params = Vec::with_capacity(method.params.len());
                        for param in &method.params {
                            params.push(crate::Param {
                                name: param.name.clone(),
                                ty: lower_cst_type_to_core(&param.ty, 0).map_err(|e| vec![e])?,
                                span: to_core_span(param.span),
                            });
                        }
                        let ret_ty = match &method.ret_ty {
                            Some(rt) => lower_cst_type_to_core(rt, 0).map_err(|e| vec![e])?,
                            None => crate::Type::Named("Unit".to_string()),
                        };
                        out.push(crate::EffectOp {
                            name: method.name.clone(),
                            params,
                            ret_ty,
                            span: to_core_span(method.span),
                        });
                    }
                    out
                } else {
                    let mut params = Vec::with_capacity(p.params.len());
                    for param in &p.params {
                        params.push(crate::Param {
                            name: param.name.clone(),
                            ty: lower_cst_type_to_core(&param.ty, 0).map_err(|e| vec![e])?,
                            span: to_core_span(param.span),
                        });
                    }
                    let ret_ty = match &p.ret_ty {
                        Some(rt) => lower_cst_type_to_core(rt, 0).map_err(|e| vec![e])?,
                        None => crate::Type::Named("Unit".to_string()),
                    };
                    vec![crate::EffectOp {
                        name: p.name.clone(),
                        params,
                        ret_ty,
                        span,
                    }]
                };
                program.effects.push(crate::EffectDecl {
                    name: p.name.clone(),
                    ops,
                    span,
                });
            }
            CstItem::Decide(d) => {
                let span = to_core_span(d.span);
                let param_hints =
                    infer_block_param_hints(&d.body, d.within.as_ref(), &module_field_hints);
                let mut param_env = module_field_hints.clone();
                let mut params = Vec::with_capacity(d.params.len());
                for param in &d.params {
                    let ty = if is_omitted_cst_type(&param.ty) {
                        let inferred = infer_omitted_hir_type(&param.name, &param_hints);
                        param_env.insert(param.name.clone(), inferred.clone());
                        hir_type_to_core_type(&inferred)
                    } else {
                        let core = lower_cst_type_to_core(&param.ty, 0).map_err(|e| vec![e])?;
                        if let CstType::Named { name, args, .. } = &param.ty
                            && args.is_empty()
                        {
                            param_env.insert(param.name.clone(), parse_hir_type_str(name));
                        }
                        core
                    };
                    params.push(crate::Param {
                        name: param.name.clone(),
                        ty,
                        span: to_core_span(param.span),
                    });
                }
                let has_check_variant = block_has_check_else_variant(&d.body, 0);
                let base_ret_ty = match &d.ret_ty {
                    Some(rt) if !is_omitted_cst_type(rt) => {
                        Some(lower_cst_type_to_core(rt, 0).map_err(|e| vec![e])?)
                    }
                    _ => None,
                };
                let ret_ty = if has_check_variant {
                    match base_ret_ty {
                        Some(existing) if is_outcome_core_type(&existing) => existing,
                        other => {
                            let ok_ty = other.unwrap_or_else(|| {
                                hir_type_to_core_type(&infer_cst_block_tail_hir_type(
                                    &d.body, &param_env,
                                ))
                            });
                            let err_ty = hir_type_to_core_type(&resolve_check_error_hir_type(
                                &d.body,
                                &declared_enums,
                            ));
                            crate::Type::Generic {
                                name: "Outcome".to_string(),
                                args: vec![ok_ty, err_ty],
                            }
                        }
                    }
                } else if let Some(rt) = &d.ret_ty {
                    if is_omitted_cst_type(rt) {
                        hir_type_to_core_type(&infer_cst_block_tail_hir_type(&d.body, &param_env))
                    } else {
                        lower_cst_type_to_core(rt, 0).map_err(|e| vec![e])?
                    }
                } else {
                    crate::Type::Named("Unit".to_string())
                };
                lower_ctx.push_scope();
                for param in &d.params {
                    lower_ctx.bind_local(param.name.clone());
                }
                let body_res = lower_cst_block_to_core(&d.body, 0, &mut lower_ctx);
                lower_ctx.pop_scope();
                let mut body = body_res.map_err(|e| vec![e])?;
                if has_check_variant {
                    lift_core_block_tail_to_outcome(&mut body);
                }
                program.functions.push(crate::FnDecl {
                    name: d.name.clone(),
                    type_params: Vec::new(),
                    params,
                    ret_ty,
                    effects: BTreeSet::new(),
                    body,
                    span,
                });
            }
            CstItem::Invariant(inv) => {
                let span = to_core_span(inv.span);
                let block = lower_cst_block_to_core(&inv.body, 0, &mut lower_ctx)
                    .map_err(|e| vec![e])?;
                let raw_expr = match block.tail {
                    Some(tail) if block.stmts.is_empty() => *tail,
                    _ => crate::Expr::Block(block),
                };
                let inv_kind = match inv.kind {
                    InvariantKind::Always => crate::TypeInvariantKind::Always,
                    InvariantKind::Keep => crate::TypeInvariantKind::Keep,
                    InvariantKind::Never => crate::TypeInvariantKind::Never,
                };
                program.spec_decls.push(crate::SpecDecl {
                    name: inv.name.clone(),
                    kind: inv_kind,
                    params: Vec::new(),
                    expr: raw_expr.clone(),
                    proof_by: inv.proof_by.clone(),
                    proof_body: None,
                    span,
                });
                let cond = match inv.kind {
                    InvariantKind::Never => crate::Expr::UnaryNot(Box::new(raw_expr)),
                    InvariantKind::Always | InvariantKind::Keep => raw_expr,
                };
                let mut specs = vec![crate::DesignSpecItem::Must(cond)];
                if let Some(proof_path) = &inv.proof_by {
                    let kind_tag = match inv.kind {
                        InvariantKind::Always => "always",
                        InvariantKind::Keep => "keep",
                        InvariantKind::Never => "never",
                    };
                    specs.push(crate::DesignSpecItem::Must(crate::Expr::Call {
                        name: ADR074_EVIDENCE_META_CALL.to_string(),
                        args: vec![
                            crate::Expr::StrLit(kind_tag.to_string()),
                            crate::Expr::StrLit(inv.name.clone()),
                            crate::Expr::StrLit(proof_path.clone()),
                        ],
                    }));
                }
                program.designs.push(crate::DesignDecl {
                    name: inv.name.clone(),
                    states: Vec::new(),
                    transitions: Vec::new(),
                    specs,
                    span,
                });
            }
            CstItem::TopBind(b) => {
                let span = to_core_span(b.span);
                if let Pattern::Construct {
                    fields,
                    has_rest: false,
                    ..
                } = &b.pattern
                    && fields.is_empty()
                    && let Expr::Ident {
                        name: bind_path, ..
                    } = &b.value
                    && let Some(std_mod) = resolve_canonical_std_module(bind_path)
                {
                    if visited_std.insert(std_mod) {
                        pending_std_mods.push(std_mod);
                    }
                } else if let Pattern::Ident(const_name, _) = &b.pattern {
                    program.functions.push(crate::FnDecl {
                        name: format!("__const_{const_name}"),
                        type_params: Vec::new(),
                        params: Vec::new(),
                        ret_ty: crate::Type::Named("Unit".to_string()),
                        effects: BTreeSet::new(),
                        body: crate::Block {
                            stmts: Vec::new(),
                            tail: Some(Box::new(
                                lower_cst_expr_to_core(&b.value, 0, &mut lower_ctx)
                                    .map_err(|e| vec![e])?,
                            )),
                            span,
                        },
                        span,
                    });
                }
            }
        }
    }

    program.functions.extend(lower_ctx.lifted_lambdas);

    let frontend = crate::canonical_ir::P1CanonicalFrontend::new();
    for std_mod in pending_std_mods {
        if let Some(std_src) = crate::std_prelude_registry::embedded_std_source(std_mod)
            && let Ok(std_cst) = frontend.parse_p1_cst(std_src)
            && let Ok(std_prog) = lower_cst_to_program_with_visited(&std_cst, visited_std)
        {
            merge_std_program_non_conflicting(&mut program, std_prog);
        }
    }

    resolve_program_variants_and_spreads(&mut program);
    Ok(program)
}

fn expand_record_spread_fields(
    type_name: &str,
    fields: &mut Vec<(String, crate::Expr)>,
    records: &[crate::RecordDecl],
) {
    let mut spread_idx = None;
    for (i, (fname, _)) in fields.iter().enumerate() {
        if fname == ".." {
            spread_idx = Some(i);
            break;
        }
    }
    let Some(idx) = spread_idx else {
        return;
    };
    let (_, base_expr) = fields.remove(idx);
    let mut declared_fields: Option<&[crate::RecordField]> = None;
    for rec in records {
        if rec.name == type_name {
            declared_fields = Some(&rec.fields);
            break;
        }
    }
    let Some(rec_fields) = declared_fields else {
        return;
    };
    let mut present = BTreeSet::new();
    for (fname, _) in fields.iter() {
        present.insert(fname.as_str());
    }
    let mut expanded = Vec::with_capacity(rec_fields.len());
    for rf in rec_fields {
        if !present.contains(rf.name.as_str()) {
            expanded.push((
                rf.name.clone(),
                crate::Expr::FieldAccess {
                    target: Box::new(base_expr.clone()),
                    field: rf.name.clone(),
                },
            ));
        }
    }
    expanded.append(fields);
    *fields = expanded;
}

fn lookup_enum_for_variant(enums: &[crate::EnumDecl], variant: &str) -> Option<String> {
    for en in enums {
        for v in &en.variants {
            if v == variant {
                return Some(en.name.clone());
            }
        }
    }
    None
}

fn resolve_enums_in_expr(
    expr: &mut crate::Expr,
    enums: &[crate::EnumDecl],
    records: &[crate::RecordDecl],
    effects: &[crate::EffectDecl],
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    match expr {
        crate::Expr::UnaryNeg(inner) | crate::Expr::UnaryNot(inner) => {
            resolve_enums_in_expr(inner, enums, records, effects, depth + 1);
        }
        crate::Expr::BinOp { lhs, rhs, .. } => {
            resolve_enums_in_expr(lhs, enums, records, effects, depth + 1);
            resolve_enums_in_expr(rhs, enums, records, effects, depth + 1);
        }
        crate::Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            resolve_enums_in_expr(cond, enums, records, effects, depth + 1);
            resolve_enums_in_expr(then_expr, enums, records, effects, depth + 1);
            resolve_enums_in_expr(else_expr, enums, records, effects, depth + 1);
        }
        crate::Expr::Call { name, args } => {
            for arg in args.iter_mut() {
                resolve_enums_in_expr(arg, enums, records, effects, depth + 1);
            }
            if let Some(crate::Expr::Var(eff_name)) = args.first() {
                let mut is_effect = false;
                for ef in effects {
                    if &ef.name == eff_name && ef.ops.iter().any(|op| &op.name == name) {
                        is_effect = true;
                        break;
                    }
                }
                if is_effect {
                    let effect_name = eff_name.clone();
                    let op = name.clone();
                    let rest = args.drain(1..).collect();
                    *expr = crate::Expr::Perform {
                        effect_name,
                        op,
                        args: rest,
                    };
                }
            }
        }
        crate::Expr::Perform { args, .. } => {
            for arg in args {
                resolve_enums_in_expr(arg, enums, records, effects, depth + 1);
            }
        }
        crate::Expr::RecordLit { type_name, fields } => {
            for (_, val) in fields.iter_mut() {
                resolve_enums_in_expr(val, enums, records, effects, depth + 1);
            }
            expand_record_spread_fields(type_name, fields, records);
        }
        crate::Expr::FieldAccess { target, field } => {
            resolve_enums_in_expr(target, enums, records, effects, depth + 1);
            if let crate::Expr::Var(en_name) = target.as_ref() {
                for en in enums {
                    if &en.name == en_name && en.variants.iter().any(|v| v == field) {
                        *expr = crate::Expr::EnumVariant {
                            enum_name: en_name.clone(),
                            variant: field.clone(),
                        };
                        return;
                    }
                }
            }
        }
        crate::Expr::EnumVariant { enum_name, variant } => {
            if enum_name == "_"
                && let Some(resolved) = lookup_enum_for_variant(enums, variant)
            {
                *enum_name = resolved;
            }
        }
        crate::Expr::Match { scrutinee, arms } => {
            resolve_enums_in_expr(scrutinee, enums, records, effects, depth + 1);
            for arm in arms {
                if arm.enum_name == "_"
                    && arm.variant != "_"
                    && let Some(resolved) = lookup_enum_for_variant(enums, &arm.variant)
                {
                    arm.enum_name = resolved;
                }
                resolve_enums_in_expr(&mut arm.body, enums, records, effects, depth + 1);
            }
        }
        crate::Expr::Block(b) => resolve_enums_in_block(b, enums, records, effects, depth + 1),
        crate::Expr::IntLit(_)
        | crate::Expr::DecimalLit { .. }
        | crate::Expr::DurationLit { .. }
        | crate::Expr::BoolLit(_)
        | crate::Expr::StrLit(_)
        | crate::Expr::Var(_) => {}
    }
}

fn resolve_enums_in_block(
    block: &mut crate::Block,
    enums: &[crate::EnumDecl],
    records: &[crate::RecordDecl],
    effects: &[crate::EffectDecl],
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    for stmt in &mut block.stmts {
        match stmt {
            crate::Stmt::Let { value, .. }
            | crate::Stmt::Var { value, .. }
            | crate::Stmt::Assign { value, .. }
            | crate::Stmt::Return { value, .. } => {
                resolve_enums_in_expr(value, enums, records, effects, depth + 1);
            }
            crate::Stmt::For {
                start, end, body, ..
            } => {
                resolve_enums_in_expr(start, enums, records, effects, depth + 1);
                resolve_enums_in_expr(end, enums, records, effects, depth + 1);
                resolve_enums_in_block(body, enums, records, effects, depth + 1);
            }
            crate::Stmt::Expr { expr, .. } => {
                resolve_enums_in_expr(expr, enums, records, effects, depth + 1);
            }
        }
    }
    if let Some(tail) = &mut block.tail {
        resolve_enums_in_expr(tail, enums, records, effects, depth + 1);
    }
}

fn resolve_program_variants_and_spreads(program: &mut crate::Program) {
    if program.enums.is_empty() && program.records.is_empty() && program.effects.is_empty() {
        return;
    }
    let enums = program.enums.clone();
    let records = program.records.clone();
    let effects = program.effects.clone();
    for func in &mut program.functions {
        resolve_enums_in_block(&mut func.body, &enums, &records, &effects, 0);
    }
    for rec in &mut program.records {
        for field in &mut rec.fields {
            if let Some(default_expr) = &mut field.default {
                resolve_enums_in_expr(default_expr, &enums, &records, &effects, 0);
            }
        }
        for method in &mut rec.methods {
            resolve_enums_in_block(&mut method.body, &enums, &records, &effects, 0);
        }
        for inv in &mut rec.invariants {
            resolve_enums_in_expr(&mut inv.expr, &enums, &records, &effects, 0);
            if let Some(proof_body) = &mut inv.proof_body {
                resolve_enums_in_block(proof_body, &enums, &records, &effects, 0);
            }
        }
    }
    for spec in &mut program.spec_decls {
        resolve_enums_in_expr(&mut spec.expr, &enums, &records, &effects, 0);
        if let Some(proof_body) = &mut spec.proof_body {
            resolve_enums_in_block(proof_body, &enums, &records, &effects, 0);
        }
    }
}

/// Structured entry point for directly lowering P-1 source into canonical `crate::Program` IR
/// while preserving exact [`crate::FrontendDiag`] spans across lexing, parsing, and lowering.
pub fn lower_p1_source_direct_structured(
    source: &str,
) -> Result<crate::Program, Vec<crate::FrontendDiag>> {
    let lex_out = crate::unified_lexer::lex(source);
    if !lex_out.diagnostics.is_empty() {
        let errs = lex_out
            .diagnostics
            .iter()
            .map(|d| crate::FrontendDiag::new(d.code, d.message.clone(), to_core_span(d.span)))
            .collect();
        return Err(errs);
    }
    let cst = crate::unified_cst::parse(&lex_out.tokens);
    lower_cst_to_program_structured(&cst)
}

/// Single entry point for directly lowering P-1 source into canonical `crate::Program` IR:
/// `unified_lexer::lex` -> `unified_cst::parse` -> `lower_cst_to_program`.
pub fn lower_p1_source_direct(source: &str) -> Result<crate::Program, Vec<String>> {
    lower_p1_source_direct_structured(source)
        .map_err(|diags| diags.iter().map(format_frontend_diag).collect())
}
