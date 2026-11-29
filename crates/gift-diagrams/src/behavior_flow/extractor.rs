//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::helpers::{
    collect_braced_block, collect_braced_strings, extract_between_parens, extract_when_guard,
    extract_with_effects, split_assignment, strip_line_comment, take_ident,
};
use super::{
    BehaviorModel, CfgStepKind, ParsedDesign, ParsedEffect, ParsedFunction, ParsedStateVar,
    ParsedTransition,
};

// ============================================================================
// Deterministic Source Extractor (Pure std)
// ============================================================================

pub(super) fn extract_behavior_model(gift_files: &BTreeMap<String, String>) -> BehaviorModel {
    let mut designs: BTreeMap<String, ParsedDesign> = BTreeMap::new();
    let mut effects: BTreeMap<String, ParsedEffect> = BTreeMap::new();
    let mut handlers: BTreeSet<String> = BTreeSet::new();
    let mut functions: BTreeMap<String, ParsedFunction> = BTreeMap::new();
    let mut global_conserves: BTreeSet<String> = BTreeSet::new();

    for src in gift_files.values() {
        let lines: Vec<&str> = src.lines().collect();
        let mut idx: usize = 0;

        while idx < lines.len() {
            let line = strip_line_comment(lines[idx]).trim();
            if line.is_empty() {
                idx += 1;
                continue;
            }

            if let Some(rest) = line.strip_prefix("spec conserves ") {
                let expr = rest.trim_end_matches(';').trim();
                if !expr.is_empty() {
                    global_conserves.insert(expr.to_string());
                }
                idx += 1;
                continue;
            }

            if let Some(rest) = line.strip_prefix("design ") {
                let name = take_ident(rest).unwrap_or_else(|| "Design".to_string());
                let (block_lines, next_idx) = collect_braced_block(&lines, idx);
                let parsed = parse_design_block(&name, &block_lines);
                designs.insert(name, parsed);
                idx = next_idx;
                continue;
            }

            if let Some(rest) = line.strip_prefix("effect ") {
                let name = take_ident(rest).unwrap_or_else(|| "Effect".to_string());
                let (block_lines, next_idx) = collect_braced_block(&lines, idx);
                let parsed = parse_effect_block(&name, &block_lines);
                effects.insert(name, parsed);
                idx = next_idx;
                continue;
            }

            if let Some(rest) = line.strip_prefix("handle ") {
                let target = take_ident(rest).unwrap_or_else(|| "EffectHandler".to_string());
                handlers.insert(target);
                let (_block_lines, next_idx) = collect_braced_block(&lines, idx);
                idx = next_idx;
                continue;
            }

            let (is_pub, fn_rest_opt) = if let Some(rest) = line.strip_prefix("pub fn ") {
                (true, Some(rest))
            } else if let Some(rest) = line.strip_prefix("fn ") {
                (false, Some(rest))
            } else {
                (false, None)
            };

            if let Some(fn_rest) = fn_rest_opt {
                let fn_name = take_ident(fn_rest).unwrap_or_else(|| "entry".to_string());
                let fn_effects = extract_with_effects(line);
                let (block_lines, next_idx) = collect_braced_block(&lines, idx);
                let parsed_fn = parse_function_block(&fn_name, is_pub, fn_effects, &block_lines);
                for step in &parsed_fn.steps {
                    if let CfgStepKind::Call { target } = step
                        && target.starts_with("handle ")
                        && let Some(h) = target.strip_prefix("handle ")
                    {
                        handlers.insert(h.to_string());
                    }
                }
                functions.insert(fn_name, parsed_fn);
                idx = next_idx;
                continue;
            }

            idx += 1;
        }
    }

    BehaviorModel {
        designs: designs.into_values().collect(),
        effects: effects.into_values().collect(),
        handlers: handlers.into_iter().collect(),
        functions: functions.into_values().collect(),
        global_conserves: global_conserves.into_iter().collect(),
    }
}

fn parse_design_block(name: &str, block_lines: &[String]) -> ParsedDesign {
    let mut states = Vec::new();
    let mut transitions = Vec::new();
    let mut must_invariants = Vec::new();
    let mut conserves_invariants = Vec::new();

    let mut i: usize = 0;
    while i < block_lines.len() {
        let line = strip_line_comment(&block_lines[i]).trim();
        if line.is_empty() {
            i += 1;
            continue;
        }

        if let Some(rest) = line
            .strip_prefix("state ")
            .or_else(|| line.strip_prefix("var "))
        {
            if let Some(sv) = parse_state_var(rest) {
                states.push(sv);
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("spec ") {
            let trimmed = rest.trim().trim_end_matches(';').trim();
            if let Some(m) = trimmed.strip_prefix("must ") {
                must_invariants.push(m.trim().to_string());
            } else if let Some(c) = trimmed.strip_prefix("conserves ") {
                conserves_invariants.push(c.trim().to_string());
            } else if let Some(f) = trimmed.strip_prefix("forbid ") {
                must_invariants.push(format!("forbid {}", f.trim()));
            } else if !trimmed.is_empty() {
                must_invariants.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("conserves ") {
            let trimmed = rest.trim().trim_end_matches(';').trim();
            if !trimmed.is_empty() {
                conserves_invariants.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("must ") {
            let trimmed = rest.trim().trim_end_matches(';').trim();
            if !trimmed.is_empty() {
                must_invariants.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("on ") {
            let cmd_name = take_ident(rest).unwrap_or_else(|| "Command".to_string());
            let params = extract_between_parens(rest).unwrap_or_default();
            let guard = extract_when_guard(rest);
            let (on_body, next_i) = collect_braced_strings(block_lines, i);
            let mut updates = Vec::new();
            let mut debits = Vec::new();
            let mut credits = Vec::new();
            let mut uses_checked_math = false;
            let mut has_fail = false;

            for body_raw in &on_body {
                let bline = strip_line_comment(body_raw).trim();
                if bline.is_empty() || bline == "{" || bline == "}" {
                    continue;
                }
                if bline.contains("+?") || bline.contains("-?") || bline.contains("*?") {
                    uses_checked_math = true;
                }
                if bline.starts_with("fail ") || bline == "fail;" || bline.contains("fail(") {
                    has_fail = true;
                }
                if let Some((lhs, rhs)) = split_assignment(bline) {
                    let lhs_clean = lhs.trim().to_string();
                    let rhs_clean = rhs.trim().trim_end_matches(';').trim().to_string();
                    if rhs_clean.contains("-?") || rhs_clean.contains(" - ") {
                        debits.push(lhs_clean.clone());
                    } else if rhs_clean.contains("+?") || rhs_clean.contains(" + ") {
                        credits.push(lhs_clean.clone());
                    }
                    updates.push((lhs_clean, rhs_clean));
                }
            }

            transitions.push(ParsedTransition {
                cmd_name,
                params,
                guard,
                updates,
                debits,
                credits,
                uses_checked_math,
                has_fail,
            });
            i = next_i;
            continue;
        }

        i += 1;
    }

    ParsedDesign {
        name: name.to_string(),
        states,
        transitions,
        must_invariants,
        conserves_invariants,
    }
}

fn parse_state_var(rest: &str) -> Option<ParsedStateVar> {
    let cleaned = rest.trim().trim_end_matches(';').trim();
    let (lhs, init_str) = match cleaned.split_once('=') {
        Some((l, r)) => (l.trim(), Some(r.trim())),
        None => (cleaned, None),
    };
    let (name_part, ty_part) = match lhs.split_once(':') {
        Some((n, t)) => (n.trim(), t.trim()),
        None => (lhs.trim(), "Int"),
    };
    let name = take_ident(name_part)?;
    let init_value = init_str
        .and_then(|s| s.replace('_', "").parse::<i128>().ok())
        .unwrap_or(0);
    Some(ParsedStateVar {
        name,
        ty: ty_part.to_string(),
        init_value,
    })
}

fn parse_effect_block(name: &str, block_lines: &[String]) -> ParsedEffect {
    let mut ops = Vec::new();
    for raw in block_lines {
        let line = strip_line_comment(raw).trim();
        if let Some(rest) = line
            .strip_prefix("fn ")
            .or_else(|| line.strip_prefix("pub fn "))
            && let Some(op_name) = take_ident(rest)
        {
            ops.push(op_name);
        }
    }
    ParsedEffect {
        name: name.to_string(),
        ops,
    }
}

fn parse_function_block(
    name: &str,
    is_pub: bool,
    effects: Vec<String>,
    block_lines: &[String],
) -> ParsedFunction {
    let mut steps = Vec::new();
    let mut uses_checked_math = false;

    let mut i: usize = 0;
    while i < block_lines.len() {
        let line = strip_line_comment(&block_lines[i]).trim();
        if line.is_empty() {
            i += 1;
            continue;
        }
        if line.contains("+?") || line.contains("-?") || line.contains("*?") {
            uses_checked_math = true;
        }

        if let Some(rest) = line.strip_prefix("if ") {
            let cond = rest.split('{').next().unwrap_or("cond").trim().to_string();
            let mut has_else = line.contains("else");
            let mut scan = i + 1;
            let limit = (i + 12).min(block_lines.len());
            while scan < limit {
                let sline = strip_line_comment(&block_lines[scan]).trim();
                if sline.starts_with("else") || sline.starts_with("} else") {
                    has_else = true;
                    break;
                }
                scan += 1;
            }
            steps.push(CfgStepKind::Branch { cond, has_else });
        } else if let Some(rest) = line.strip_prefix("match ") {
            let scrutinee = rest.split('{').next().unwrap_or("value").trim().to_string();
            let (match_lines, next_i) = collect_braced_strings(block_lines, i);
            let mut arms = Vec::new();
            for ml in &match_lines {
                let trimmed = strip_line_comment(ml).trim();
                if let Some((pat, _)) = trimmed.split_once("=>") {
                    let p = pat.trim();
                    if !p.is_empty() {
                        arms.push(p.to_string());
                    }
                }
            }
            if arms.is_empty() {
                arms.push("Ok(_)".to_string());
                arms.push("Fail(_)".to_string());
            }
            steps.push(CfgStepKind::Match { scrutinee, arms });
            i = next_i;
            continue;
        } else if let Some(rest) = line.strip_prefix("while ") {
            let cond = rest.split('{').next().unwrap_or("cond").trim().to_string();
            steps.push(CfgStepKind::Loop {
                kind: "while".to_string(),
                cond,
            });
        } else if let Some(rest) = line.strip_prefix("for ") {
            let cond = rest
                .split('{')
                .next()
                .unwrap_or("item in iter")
                .trim()
                .to_string();
            steps.push(CfgStepKind::Loop {
                kind: "for".to_string(),
                cond,
            });
        } else if line.starts_with("loop ") || line == "loop {" {
            steps.push(CfgStepKind::Loop {
                kind: "loop".to_string(),
                cond: "unbounded_guard".to_string(),
            });
        } else if line.starts_with("fail ") || line == "fail;" || line.contains("fail(") {
            let reason = line.trim_end_matches(';').to_string();
            steps.push(CfgStepKind::Fail { reason });
        } else if let Some(rest) = line.strip_prefix("handle ") {
            let target = take_ident(rest).unwrap_or_else(|| "Effect".to_string());
            steps.push(CfgStepKind::Call {
                target: format!("handle {target}"),
            });
        }

        i += 1;
    }

    ParsedFunction {
        name: name.to_string(),
        is_pub,
        effects,
        steps,
        uses_checked_math,
    }
}
