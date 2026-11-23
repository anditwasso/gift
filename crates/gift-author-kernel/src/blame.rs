//! M1 Bidirectional Conflict & Blame Lifting (`src/blame.rs`) with physical zero-jargon firewall.
//! Strictly adheres to Axiom A5 (bounded finite OriginMap + MUS ID blame maps) and Rule R3
//! (hard invariants strictly dominate soft preferences).

use serde::{Deserialize, Serialize};
use crate::{
    captured_input::PreparationNeed,
    model::Diagnostic,
    rust_target::{M0BoundaryCategory, RustGenerationResult, classify_m0_boundary},
    surface::{ClauseKind, OriginMap, OriginSpan, SurfaceObligationTable},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlameSeverity {
    HardConflict,
    UnresolvedDecision,
    BoundaryHalt,
    PreferenceWarning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusinessLocation {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub clause_name: String,
    pub clause_kind: ClauseKind,
    pub via_sugar: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusinessDiagnostic {
    pub category: M0BoundaryCategory,
    pub severity: BlameSeverity,
    pub summary: String,
    pub locations: Vec<BusinessLocation>,
    pub remediation: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalMusConflict {
    pub mus_clause_ids: Vec<String>,
    #[serde(default)]
    pub mcs_drop_candidates: Vec<String>,
}

/// Physical zero-jargon firewall: no serialized BusinessDiagnostic may leak any internal
/// compiler or Rust target token back to the business surface.
pub const FORBIDDEN_JARGON_TOKENS: &[&str] = &[
    "__gift_", "__must_", "__forbid_", "__eventually_", "__permit_", "__prefer_", "__guard_",
    "r#", "i64", "u64", "usize", "Vec<", "BTreeMap", "BTreeSet",
    "Option<", "Result<", "String::from", "core:function", "core:type", "core:constant",
    "TypeId", "SourceId", "DeclarationId", "LocalBindingId", "CallableAnalysis",
    "SignatureResolution", "NeedsRust", "NeedsCapture", "NeedsDirectCallee",
    "design-converged", "serde_json", "expanded pointer", "rustc", "crate",
];

fn sanitize_sugar_hop(raw: &str) -> String {
    if FORBIDDEN_JARGON_TOKENS.iter().any(|tok| raw.contains(tok)) {
        "domain_sugar_hop".to_owned()
    } else {
        raw.to_owned()
    }
}

fn span_to_location(span: &OriginSpan) -> BusinessLocation {
    let (line, column) = span
        .sugar_chain
        .first()
        .map(|root| (root.invoke_line, root.invoke_col))
        .unwrap_or((span.start_line, span.start_col));
    let via_sugar = span
        .sugar_chain
        .iter()
        .enumerate()
        .map(|(hop_idx, f)| {
            let formatted = if hop_idx == 0 {
                format!("{}::{} @ line {}", f.profile_id, f.template_name, f.invoke_line)
            } else {
                format!("{}::{} @ template_line {}", f.profile_id, f.template_name, f.invoke_line)
            };
            sanitize_sugar_hop(&formatted)
        })
        .collect();
    BusinessLocation {
        file: span.file.clone(),
        line,
        column,
        clause_name: sanitize_business_text(&span.clause_name),
        clause_kind: span.clause_kind,
        via_sugar,
    }
}

fn sanitize_business_text(text: &str) -> String {
    let clean = text
        .replace("__must_", "")
        .replace("__forbid_", "")
        .replace("__eventually_", "")
        .replace("__permit_", "")
        .replace("__prefer_", "")
        .replace("__guard_", "");
    for tok in FORBIDDEN_JARGON_TOKENS {
        if clean.contains(tok) {
            return "业务契约校验发现结构或类型边界冲突，请检查对应条款的声明与取值。".to_owned();
        }
    }
    clean
}

pub struct ConflictLifter<'a> {
    origin_map: &'a OriginMap,
    obligations: &'a SurfaceObligationTable,
}

impl<'a> ConflictLifter<'a> {
    pub fn new(origin_map: &'a OriginMap, obligations: &'a SurfaceObligationTable) -> Self {
        Self { origin_map, obligations }
    }

    /// Longest-prefix JSON Pointer fallback -> OriginSpan lookup.
    pub fn resolve_pointer(&self, json_pointer: &str) -> Option<&'a OriginSpan> {
        if let Some(span) = self.origin_map.by_json_pointer.get(json_pointer) {
            return Some(span);
        }
        let mut cur = json_pointer;
        while let Some(idx) = cur.rfind('/') {
            cur = &cur[..idx];
            if cur.is_empty() { break; }
            if let Some(span) = self.origin_map.by_json_pointer.get(cur) {
                return Some(span);
            }
        }
        if let Some(rest) = json_pointer.strip_prefix("/definitions/") {
            let def_name = rest.split('/').next().unwrap_or("");
            if let Some(span) = self.origin_map.by_definition.get(def_name) {
                return Some(span);
            }
        }
        None
    }

    pub fn lift_need(&self, need: &PreparationNeed) -> BusinessDiagnostic {
        let category = classify_m0_boundary(&need.code);
        let loc = self.resolve_pointer(&need.path).map(span_to_location);
        let clause = loc.as_ref().map(|l| l.clause_name.as_str()).unwrap_or("当前业务模块");
        let summary = match category {
            M0BoundaryCategory::ResourceLimit =>
                format!("条款「{clause}」触发编译安全预算上限，请拆分模块或收敛嵌套深度。"),
            M0BoundaryCategory::UnresolvedInput =>
                format!("条款「{clause}」引用了尚未绑定或缺失的外部依赖，请补齐前置声明。"),
            M0BoundaryCategory::OutsideM0Carrier =>
                format!("条款「{clause}」超出当前离散确定性载体边界，请使用受支持的业务类型与纯控制结构。"),
            M0BoundaryCategory::UninterpretedDialect =>
                format!("条款「{clause}」包含未注册的领域契约方言，请检查 Profile 配置。"),
            M0BoundaryCategory::SemanticRejection =>
                format!("条款「{clause}」未通过业务语义与边界一致性校验，请核对类型、分支覆盖与约束定义。"),
        };
        BusinessDiagnostic {
            category,
            severity: BlameSeverity::BoundaryHalt,
            summary: sanitize_business_text(&summary),
            locations: loc.into_iter().collect(),
            remediation: Some("请根据定位行号修正对应业务条款后重新编译。".to_owned()),
        }
    }

    pub fn lift_diagnostic(&self, diag: &Diagnostic) -> BusinessDiagnostic {
        let category = classify_m0_boundary(&diag.code);
        let loc = self.resolve_pointer(&diag.path).map(span_to_location);
        let clause = loc.as_ref().map(|l| l.clause_name.as_str()).unwrap_or("当前业务条款");
        let summary = match diag.code.as_str() {
            "TypeMismatch" => format!("条款「{clause}」的取值类型与契约声明不一致，请核对字段与运算类型。"),
            "InvalidMatch" => format!("条款「{clause}」未覆盖所有业务状态分支，请补全遗漏的状态处理。"),
            "NeedsProfileBinding" => "引用了未注册的外部领域语法糖 Profile，请先加载对应 Profile 后再编译。".to_owned(),
            "OutsideM0Carrier" => "业务契约中出现了浮点或非离散表达，违反确定性整数边界公理。".to_owned(),
            "ResourceLimit" => "语法糖展开或校验步数超出安全预算上限，已诚实停机。".to_owned(),
            "MissingCapabilityAuthority" => format!("外部能力逃生舱「{clause}」声明了副作用但缺少宿主授权声明，违反权限正交规则。"),
            "ExternCapabilityInvalidSignature" => format!("外部能力逃生舱「{clause}」的接口签名包含不受支持的类型，请核对参数与返回声明。"),
            "InvalidCapabilityEffect" => format!("外部能力逃生舱「{clause}」的副作用声明不合规，请核对外部能力契约。"),
            "DuplicateLinearAuthority" => format!("外部能力逃生舱「{clause}」重复声明了同一一次性宿主授权，请移除重复项。"),
            _ => format!("条款「{clause}」存在语法或语义契约错误，请核对对应业务声明。"),
        };
        BusinessDiagnostic {
            category,
            severity: BlameSeverity::HardConflict,
            summary: sanitize_business_text(&summary),
            locations: loc.into_iter().collect(),
            remediation: Some("请按定位条款修正业务契约声明。".to_owned()),
        }
    }

    /// Lifts an external finite MUS conflict package back to `.gift` business clauses,
    /// enforcing Rule R3: hard invariants strictly dominate soft preferences.
    pub fn lift_mus(&self, mus: &ExternalMusConflict) -> BusinessDiagnostic {
        let mut locations = Vec::new();
        let mut hard_names = Vec::new();
        let mut has_hard = false;
        for cid in &mus.mus_clause_ids {
            if let Some(entry) = self.obligations.obligations.iter().find(|o| &o.clause_id == cid) {
                if entry.hard {
                    has_hard = true;
                    hard_names.push(entry.origin.clause_name.clone());
                }
                locations.push(span_to_location(&entry.origin));
            } else if let Some(span) = self.origin_map.by_clause_id.get(cid) {
                locations.push(span_to_location(span));
            }
        }
        // R3 enforcement: never suggest relaxing a hard invariant via soft preferences
        let safe_drops: Vec<String> = mus.mcs_drop_candidates.iter()
            .filter(|cid| {
                if !has_hard { return true; }
                self.obligations.obligations.iter()
                    .find(|o| &o.clause_id == *cid)
                    .map(|o| !o.hard)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        let summary = if has_hard {
            format!("以下硬业务红线存在不可同时满足的冲突：{}（软偏好不可抵消硬红线）。", hard_names.join("、"))
        } else {
            "多条业务条款存在不可同时满足的约束冲突，请明确取舍。".to_owned()
        };
        let remediation = if !safe_drops.is_empty() {
            Some(format!("可先放宽非硬性偏好条款：{}", safe_drops.join("、")))
        } else {
            Some("硬红线之间存在本质冲突，必须由业务负责人显式修改或删减其中一条硬红线。".to_owned())
        };
        BusinessDiagnostic {
            category: M0BoundaryCategory::SemanticRejection,
            severity: BlameSeverity::HardConflict,
            summary: sanitize_business_text(&summary),
            locations,
            remediation: remediation.map(|r| sanitize_business_text(&r)),
        }
    }


    pub fn lift_empty_module(&self, locator: &str) -> BusinessDiagnostic {
        BusinessDiagnostic {
            category: M0BoundaryCategory::UnresolvedInput,
            severity: BlameSeverity::BoundaryHalt,
            summary: sanitize_business_text(&format!(
                "业务契约模块「{locator}」不包含任何类型、状态、转换、外部能力或约束条款，已诚实停机。"
            )),
            locations: Vec::new(),
            remediation: Some("请至少声明一个业务数据结构、状态转换、外部能力或业务红线条款后再编译。".to_owned()),
        }
    }

    pub fn lift_mixed_declarative_executable(&self) -> Vec<BusinessDiagnostic> {
        self.obligations
            .declarative_transitions
            .iter()
            .map(|tr| {
                let loc = span_to_location(&tr.origin);
                let clause = loc.clause_name.clone();
                BusinessDiagnostic {
                    category: M0BoundaryCategory::UnresolvedInput,
                    severity: BlameSeverity::BoundaryHalt,
                    summary: sanitize_business_text(&format!(
                        "转换条款「{clause}」缺少确定性执行体，但当前模块同时包含可执行约束或转换，声明式与可执行片段不可混用。"
                    )),
                    locations: vec![loc],
                    remediation: Some("请为该转换补齐确定性执行逻辑，或将纯声明式架构蓝图与可执行模块拆分为独立文件。".to_owned()),
                }
            })
            .collect()
    }

    pub fn lift_calm_violations(&self, calm_report: &crate::diagram::CalmReport) -> Vec<BusinessDiagnostic> {
        calm_report
            .unprotected_coordination_points
            .iter()
            .map(|subject_id| {
                let loc = self.origin_map.by_clause_id.get(subject_id).map(span_to_location);
                let clause = loc.as_ref().map(|l| l.clause_name.as_str()).unwrap_or(subject_id.as_str());
                BusinessDiagnostic {
                    category: M0BoundaryCategory::SemanticRejection,
                    severity: BlameSeverity::HardConflict,
                    summary: sanitize_business_text(&format!(
                        "非单调协调操作「{clause}」声明了状态写入或外部副作用，但缺少显式宿主授权边界，违反 CALM 协调与权限正交规则。"
                    )),
                    locations: loc.into_iter().collect(),
                    remediation: Some("请为该操作补齐显式 authority 授权边界，或移除副作用使其收敛为无协调单调计算。".to_owned()),
                }
            })
            .collect()
    }

    pub fn lift_all(
        &self,
        generation: Option<&RustGenerationResult>,
        external_mus: &[ExternalMusConflict],
    ) -> Vec<BusinessDiagnostic> {
        let mut out = Vec::new();
        for hole in &self.obligations.holes {
            out.push(BusinessDiagnostic {
                category: M0BoundaryCategory::UnresolvedInput,
                severity: BlameSeverity::UnresolvedDecision,
                summary: sanitize_business_text(&format!(
                    "存在未拍板的业务权衡槽「{}」（共 {} 个候选项），必须由业务方明确选择后才能生成目标代码。",
                    hole.name, hole.options_count
                )),
                locations: vec![span_to_location(&hole.origin)],
                remediation: Some(sanitize_business_text(hole.reason.as_deref().unwrap_or("请在请求中绑定该决策槽的最终取值。"))),
            });
        }
        for mus in external_mus {
            out.push(self.lift_mus(mus));
        }
        if let Some(gen_res) = generation {
            for need in &gen_res.needs {
                out.push(self.lift_need(need));
            }
            for prob in &gen_res.problems {
                out.push(self.lift_need(prob));
            }
        }
        out
    }
}

pub fn assert_zero_jargon_leak(diags: &[BusinessDiagnostic]) -> Result<(), Vec<String>> {
    let serialized = serde_json::to_string(diags).unwrap_or_default();
    let mut leaked = Vec::new();
    for tok in FORBIDDEN_JARGON_TOKENS {
        if serialized.contains(tok) {
            leaked.push((*tok).to_owned());
        }
    }
    if leaked.is_empty() { Ok(()) } else { Err(leaked) }
}
