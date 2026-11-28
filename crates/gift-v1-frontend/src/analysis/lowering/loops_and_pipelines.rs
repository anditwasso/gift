// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 **Bounded Loops & Fused `|>` Pipeline Lowering** to Zero-Alloc Rust Iterators.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Zone A (`core_m0`) totality enforcement: rejects unbounded `while` loops lacking both a
//!   `decreases` rank expression and a `max_iters` fuel cap with [`ERR_LOOP_UNBOUNDED`]
//!   (`"E-LOOP-UNBOUNDED"`).
//!
//!   Deterministic lowering of `ForRange` loops to `for <var> in <start>i128..<end>i128 { ... }`
//!   and `WhileBounded` loops to fuel/rank-guarded Rust loops.
//!
//!   Zero-allocation fused pipeline lowering (`|>`) to chained `.iter().copied().map(...).filter(...).sum::<i128>()`
//!   iterator adapters with no intermediate `Vec` allocations.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Diagnostic code emitted when a `while` loop in Zone A lacks both a `decreases` rank
/// expression and a `max_iters` iteration cap.
pub const ERR_LOOP_UNBOUNDED: &str = "E-LOOP-UNBOUNDED";

/// Diagnostic code emitted when a loop variable identifier is empty or syntactically invalid.
pub const ERR_LOOP_INVALID_VAR: &str = "E-LOOP-INVALID-VAR";

/// Diagnostic code emitted when a `while` loop condition expression is empty.
pub const ERR_LOOP_EMPTY_COND: &str = "E-LOOP-EMPTY-COND";

/// Specification of a Gift v1.0 loop construct to be verified and lowered to Rust.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LoopSpec {
    /// Bounded half-open integer range loop: `for <var> in <start>..<end> { <body> }`.
    ForRange {
        /// Loop induction variable name.
        var: String,
        /// Inclusive lower bound.
        start: i128,
        /// Exclusive upper bound.
        end: i128,
        /// Lowered Rust statement body executed on each iteration.
        body_rust: String,
    },
    /// Condition-driven `while` loop with optional termination witnesses (`decreases` rank
    /// expression and/or static `max_iters` fuel budget).
    WhileBounded {
        /// Lowered Rust boolean condition expression.
        cond_rust: String,
        /// Optional well-founded non-negative `decreases` ranking expression (in Rust syntax).
        decreases_expr: Option<String>,
        /// Optional static upper bound on loop iterations (fuel cap).
        max_iters: Option<u64>,
        /// Lowered Rust statement body executed on each iteration.
        body_rust: String,
    },
}

/// A single stage in a Gift v1.0 fused `|>` data pipeline.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PipeStage {
    /// Element-wise transformation: `|> map(|<var>| <expr_rust>)`.
    Map {
        /// Closure parameter name.
        var: String,
        /// Rust expression computing the mapped element.
        expr_rust: String,
    },
    /// Predicate filter: `|> filter(|&<var>| <pred_rust>)`.
    Filter {
        /// Closure parameter name (bound by copy via `|&<var>|`).
        var: String,
        /// Rust boolean predicate expression.
        pred_rust: String,
    },
    /// Terminal summation reduction: `|> sum` -> `.sum::<i128>()`.
    Sum,
}

/// Deterministic summary of a lowered pipeline's stages and bound closure variables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineSummary {
    /// Total number of pipeline stages.
    pub stage_count: usize,
    /// Stage counts keyed by stage kind (`"filter"`, `"map"`, `"sum"`).
    pub stage_histogram: BTreeMap<String, usize>,
    /// Distinct closure variable identifiers bound across `Map` and `Filter` stages.
    pub bound_vars: BTreeSet<String>,
    /// Whether the pipeline terminates with a `Sum` reduction.
    pub is_terminal_sum: bool,
    /// Zero-allocation guarantee flag (always `true` for fused iterator lowering).
    pub zero_alloc: bool,
}

/// Validates that `ident` is a non-empty ASCII Rust identifier.
fn is_valid_rust_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {
            chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        }
        _ => false,
    }
}

/// Indents each non-empty line of `body` by `spaces` spaces for deterministic formatting.
fn indent_body(body: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .lines()
        .map(|line| {
            let l = line.trim_end();
            if l.is_empty() {
                String::new()
            } else {
                format!("{pad}{l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Lowers a Gift v1.0 [`LoopSpec`] to deterministic, safe Rust source code.
///
/// # Zone A Enforcement
/// When `zone_a == true`, a [`LoopSpec::WhileBounded`] lacking **both** a non-empty
/// `decreases_expr` and a `max_iters` cap is rejected with [`ERR_LOOP_UNBOUNDED`]
/// (`"E-LOOP-UNBOUNDED"`).
///
/// # Lowering Rules
///
///   [`LoopSpec::ForRange`] lowers to `for <var> in <start>i128..<end>i128 { ... }`.
///
///   [`LoopSpec::WhileBounded`] lowers to a fuel- and/or rank-guarded Rust `while` loop
///   wrapped in a hygienic block `{ ... }` so guard variables cannot collide with user bindings.
pub fn lower_loop_to_rust(spec: &LoopSpec, zone_a: bool) -> Result<String, String> {
    match spec {
        LoopSpec::ForRange {
            var,
            start,
            end,
            body_rust,
        } => {
            let var_trimmed = var.trim();
            if !is_valid_rust_ident(var_trimmed) {
                return Err(format!(
                    "{ERR_LOOP_INVALID_VAR}: invalid loop induction variable `{var}`"
                ));
            }
            let indented = indent_body(body_rust, 4);
            if indented.is_empty() {
                Ok(format!("for {var_trimmed} in {start}i128..{end}i128 {{}}"))
            } else {
                Ok(format!(
                    "for {var_trimmed} in {start}i128..{end}i128 {{\n{indented}\n}}"
                ))
            }
        }
        LoopSpec::WhileBounded {
            cond_rust,
            decreases_expr,
            max_iters,
            body_rust,
        } => {
            let cond = cond_rust.trim();
            if cond.is_empty() {
                return Err(format!(
                    "{ERR_LOOP_EMPTY_COND}: while loop condition must not be empty"
                ));
            }

            let rank_expr = decreases_expr
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            if zone_a && rank_expr.is_none() && max_iters.is_none() {
                return Err(format!(
                    "{ERR_LOOP_UNBOUNDED}: Zone A while loop requires `decreases` rank expression or `max_iters` fuel bound"
                ));
            }

            let indented_body = indent_body(body_rust, 8);

            // Unbounded Zone B/C fallback when neither guard is present.
            if rank_expr.is_none() && max_iters.is_none() {
                let body = indent_body(body_rust, 4);
                return if body.is_empty() {
                    Ok(format!("while {cond} {{}}"))
                } else {
                    Ok(format!("while {cond} {{\n{body}\n}}"))
                };
            }

            let mut lines: Vec<String> = Vec::new();
            lines.push("{".to_string());

            if let Some(limit) = max_iters {
                lines.push(format!("    let mut __gift_fuel: u64 = {limit}u64;"));
            }
            if rank_expr.is_some() {
                lines.push("    let mut __gift_prev_rank: Option<i128> = None;".to_string());
            }

            lines.push(format!("    while {cond} {{"));

            if max_iters.is_some() {
                lines.push("        if __gift_fuel == 0u64 { break; }".to_string());
                lines.push("        __gift_fuel -= 1u64;".to_string());
            }

            if let Some(rank) = rank_expr {
                lines.push(format!("        let __gift_rank: i128 = ({rank}) as i128;"));
                lines.push("        if __gift_rank < 0i128 { break; }".to_string());
                lines.push(
                    "        if let Some(__gift_prev) = __gift_prev_rank { if __gift_rank >= __gift_prev { break; } }"
                        .to_string(),
                );
                lines.push("        __gift_prev_rank = Some(__gift_rank);".to_string());
            }

            if !indented_body.is_empty() {
                lines.push(indented_body);
            }

            lines.push("    }".to_string());
            lines.push("}".to_string());

            Ok(lines.join("\n"))
        }
    }
}

/// Lowers a Gift v1.0 `|>` pipeline over `source_expr` into a fused, zero-allocation Rust
/// iterator expression.
///
/// Example output:
/// `xs.iter().copied().map(|x| x * 2).filter(|&x| x > 10).sum::<i128>()`
pub fn lower_pipeline_to_rust(source_expr: &str, stages: &[PipeStage]) -> String {
    let mut out = format!("{}.iter().copied()", source_expr.trim());
    for stage in stages {
        match stage {
            PipeStage::Map { var, expr_rust } => {
                out.push_str(&format!(".map(|{}| {})", var.trim(), expr_rust.trim()));
            }
            PipeStage::Filter { var, pred_rust } => {
                out.push_str(&format!(".filter(|&{}| {})", var.trim(), pred_rust.trim()));
            }
            PipeStage::Sum => {
                out.push_str(".sum::<i128>()");
            }
        }
    }
    out
}

/// Computes a deterministic [`PipelineSummary`] using `BTreeMap` and `BTreeSet`.
pub fn summarize_pipeline(stages: &[PipeStage]) -> PipelineSummary {
    let mut stage_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut bound_vars: BTreeSet<String> = BTreeSet::new();

    for stage in stages {
        match stage {
            PipeStage::Map { var, .. } => {
                *stage_histogram.entry("map".to_string()).or_insert(0) += 1;
                bound_vars.insert(var.trim().to_string());
            }
            PipeStage::Filter { var, .. } => {
                *stage_histogram.entry("filter".to_string()).or_insert(0) += 1;
                bound_vars.insert(var.trim().to_string());
            }
            PipeStage::Sum => {
                *stage_histogram.entry("sum".to_string()).or_insert(0) += 1;
            }
        }
    }

    PipelineSummary {
        stage_count: stages.len(),
        stage_histogram,
        bound_vars,
        is_terminal_sum: matches!(stages.last(), Some(PipeStage::Sum)),
        zero_alloc: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_range_lowers_to_i128_range_loop() {
        let spec = LoopSpec::ForRange {
            var: "x".to_string(),
            start: 0,
            end: 10,
            body_rust: "acc += x;".to_string(),
        };
        let rust = lower_loop_to_rust(&spec, true).expect("valid ForRange must lower");
        assert_eq!(rust, "for x in 0i128..10i128 {\n    acc += x;\n}");
    }

    #[test]
    fn zone_a_rejects_unbounded_while_with_e_loop_unbounded() {
        let spec = LoopSpec::WhileBounded {
            cond_rust: "running".to_string(),
            decreases_expr: None,
            max_iters: None,
            body_rust: "step();".to_string(),
        };
        let err = lower_loop_to_rust(&spec, true).expect_err("Zone A must reject unbounded while");
        assert!(
            err.contains(ERR_LOOP_UNBOUNDED),
            "expected {ERR_LOOP_UNBOUNDED}, got: {err}"
        );
    }

    #[test]
    fn zone_a_rejects_blank_decreases_without_max_iters() {
        let spec = LoopSpec::WhileBounded {
            cond_rust: "n > 0".to_string(),
            decreases_expr: Some("   ".to_string()),
            max_iters: None,
            body_rust: "n -= 1;".to_string(),
        };
        let err = lower_loop_to_rust(&spec, true).expect_err("blank decreases must be rejected");
        assert!(err.contains(ERR_LOOP_UNBOUNDED));
    }

    #[test]
    fn zone_a_accepts_while_with_max_iters_fuel_guard() {
        let spec = LoopSpec::WhileBounded {
            cond_rust: "n > 0".to_string(),
            decreases_expr: None,
            max_iters: Some(64),
            body_rust: "n -= 1;".to_string(),
        };
        let rust = lower_loop_to_rust(&spec, true).expect("fuel-bounded while must lower");
        assert!(rust.contains("let mut __gift_fuel: u64 = 64u64;"));
        assert!(rust.contains("if __gift_fuel == 0u64 { break; }"));
        assert!(rust.contains("__gift_fuel -= 1u64;"));
        assert!(rust.contains("while n > 0 {"));
        assert!(rust.contains("n -= 1;"));
    }

    #[test]
    fn zone_a_accepts_while_with_decreases_rank_guard() {
        let spec = LoopSpec::WhileBounded {
            cond_rust: "n > 0".to_string(),
            decreases_expr: Some("n".to_string()),
            max_iters: None,
            body_rust: "n -= 1;".to_string(),
        };
        let rust = lower_loop_to_rust(&spec, true).expect("rank-bounded while must lower");
        assert!(rust.contains("let mut __gift_prev_rank: Option<i128> = None;"));
        assert!(rust.contains("let __gift_rank: i128 = (n) as i128;"));
        assert!(rust.contains("if __gift_rank >= __gift_prev { break; }"));
    }

    #[test]
    fn zone_a_accepts_while_with_both_fuel_and_rank_guards() {
        let spec = LoopSpec::WhileBounded {
            cond_rust: "n > 0".to_string(),
            decreases_expr: Some("n".to_string()),
            max_iters: Some(100),
            body_rust: "n -= 1;".to_string(),
        };
        let rust = lower_loop_to_rust(&spec, true).expect("dual-bounded while must lower");
        assert!(rust.contains("let mut __gift_fuel: u64 = 100u64;"));
        assert!(rust.contains("let __gift_rank: i128 = (n) as i128;"));
    }

    #[test]
    fn non_zone_a_allows_unbounded_while() {
        let spec = LoopSpec::WhileBounded {
            cond_rust: "keep_going()".to_string(),
            decreases_expr: None,
            max_iters: None,
            body_rust: "poll();".to_string(),
        };
        let rust = lower_loop_to_rust(&spec, false).expect("non-Zone-A while must lower");
        assert_eq!(rust, "while keep_going() {\n    poll();\n}");
    }

    #[test]
    fn pipeline_lowers_to_fused_zero_alloc_rust_iterator() {
        let stages = vec![
            PipeStage::Map {
                var: "x".to_string(),
                expr_rust: "x * 2".to_string(),
            },
            PipeStage::Filter {
                var: "x".to_string(),
                pred_rust: "x > 10".to_string(),
            },
            PipeStage::Sum,
        ];
        let rust = lower_pipeline_to_rust("xs", &stages);
        assert_eq!(
            rust,
            "xs.iter().copied().map(|x| x * 2).filter(|&x| x > 10).sum::<i128>()"
        );

        let summary = summarize_pipeline(&stages);
        assert_eq!(summary.stage_count, 3);
        assert_eq!(summary.stage_histogram.get("map"), Some(&1));
        assert_eq!(summary.stage_histogram.get("filter"), Some(&1));
        assert_eq!(summary.stage_histogram.get("sum"), Some(&1));
        assert!(summary.bound_vars.contains("x"));
        assert!(summary.is_terminal_sum);
        assert!(summary.zero_alloc);
    }
}
