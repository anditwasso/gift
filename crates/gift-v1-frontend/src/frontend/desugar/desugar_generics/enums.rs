// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

//! Pass 0.5: Generic enum declarations and type-argument erasure
//! for [`crate::surface_desugarer`].

use std::collections::{BTreeMap, BTreeSet};

use super::super::desugar_types::{
    DesugarStats, RawKind, RawTok, count_token_newlines, diag, next_sig, pad_newlines,
    render_tokens,
};
use super::helpers::parse_explicit_type_args;

const ERR_TYP_GENERIC_ARITY: &str = "E-TYP-GENERIC-ARITY";

// ============================================================================
// Pass 0.5: Generic Enum Declarations & Type-Argument Erasure
// ============================================================================

pub(in crate::surface_desugarer) fn desugar_generic_enums(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut generic_enums: BTreeMap<String, usize> = BTreeMap::new();
    let mut decl_lt_indices: BTreeSet<usize> = BTreeSet::new();

    // Step A: Scan top-level generic enum declarations (`[pub] type Name<T1, ...> = V1 | V2;`)
    // where the RHS after `=` does NOT start with `{` (which is a generic record).
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 {
            let type_idx_opt = if toks[i].is_ident("pub") {
                next_sig(toks, i + 1).filter(|&n| toks[n].is_ident("type"))
            } else if toks[i].is_ident("type") {
                Some(i)
            } else {
                None
            };

            if let Some(type_idx) = type_idx_opt
                && let Some(name_idx) = next_sig(toks, type_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
                && let Some(lt_idx) = next_sig(toks, name_idx + 1)
                && toks[lt_idx].is_punct("<")
                && let Some((type_params, gt_idx)) = parse_explicit_type_args(toks, lt_idx)
                && !type_params.is_empty()
                && let Some(eq_idx) = next_sig(toks, gt_idx + 1)
                && toks[eq_idx].is_punct("=")
                && let Some(rhs_idx) = next_sig(toks, eq_idx + 1)
                && !toks[rhs_idx].is_punct("{")
                && toks[rhs_idx].kind == RawKind::Ident
                && !toks[rhs_idx].is_keyword()
            {
                let mut cursor = rhs_idx;
                let mut valid_enum = true;
                loop {
                    if toks[cursor].kind != RawKind::Ident || toks[cursor].is_keyword() {
                        valid_enum = false;
                        break;
                    }
                    let Some(next_idx) = next_sig(toks, cursor + 1) else {
                        valid_enum = false;
                        break;
                    };
                    if toks[next_idx].is_punct("|") {
                        let Some(v_idx) = next_sig(toks, next_idx + 1) else {
                            valid_enum = false;
                            break;
                        };
                        cursor = v_idx;
                        continue;
                    }
                    if toks[next_idx].is_punct(";") {
                        cursor = next_idx;
                        break;
                    }
                    valid_enum = false;
                    break;
                }
                if valid_enum {
                    generic_enums.insert(toks[name_idx].text.clone(), type_params.len());
                    decl_lt_indices.insert(lt_idx);
                    stats.generic_enums_desugared += 1;
                    i = cursor + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    if generic_enums.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Strip `<T1, ...>` from generic enum declarations and `<Arg1, ...>` from references
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < toks.len() {
        if toks[idx].kind == RawKind::Ident
            && !toks[idx].is_keyword()
            && let Some(&expected_arity) = generic_enums.get(&toks[idx].text)
            && let Some(lt_idx) = next_sig(toks, idx + 1)
            && toks[lt_idx].is_punct("<")
            && let Some((args, gt_idx)) = parse_explicit_type_args(toks, lt_idx)
        {
            if !decl_lt_indices.contains(&lt_idx) && args.len() != expected_arity {
                return Err(diag(
                    ERR_TYP_GENERIC_ARITY,
                    format!(
                        "generic enum `{}` expects {} type argument(s), got {}",
                        toks[idx].text,
                        expected_arity,
                        args.len()
                    ),
                    toks[idx].line,
                    toks[idx].col,
                ));
            }
            out.push_str(&toks[idx].text);
            let nl = count_token_newlines(&toks[idx + 1..=gt_idx]);
            if nl > 0 {
                out.push_str(&pad_newlines(String::new(), nl));
            }
            idx = gt_idx + 1;
            continue;
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }

    Ok((out, true))
}
