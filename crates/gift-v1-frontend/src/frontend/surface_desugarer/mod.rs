//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Deterministic, zero-loss Surface-to-Canonical Gift v1.0 Source Desugarer.
//!
//! Rewrites ergonomic Gift v1.0 surface constructs into canonical LL(1) Gift v1.0
//! syntax before [`crate::parse`], preserving line numbers and emitting proof-level
//! syntax diagnostics on malformed sugar.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` with strictly deterministic `BTreeMap`/`BTreeSet` (zero `HashMap`/`HashSet`)
//!
//!   Comment- and string-literal-aware lossless tokenization
//!
//!   Already-canonical `.gift` files are returned byte-for-byte untouched
//!
//!   Line numbers are preserved across all rewrites

use std::collections::{BTreeMap, BTreeSet};


#[path = "../desugar/desugar_generics/mod.rs"]
mod desugar_generics;
#[path = "../desugar/desugar_types.rs"]
mod desugar_types;

mod expr_passes;
#[path = "surface.rs"]
mod p1_surface;
mod spec_handle_passes;

pub use desugar_types::{DesugarReport, GuardedArmMeta};

use desugar_generics::{
    collect_generic_record_names, desugar_generic_enums, desugar_generic_functions,
    desugar_generic_records, parse_explicit_type_args, rewrite_concrete_generic_record_refs,
};
use desugar_types::{
    DesugarStats, FileDecls, FnScope, RawKind, RawTok, collect_decls, count_token_newlines, diag,
    find_matching_delim, find_matching_delim_rev, find_top_level_ident, find_top_level_punct,
    is_binary_op_punct, is_expr_prefix_keyword, lex_lossless, next_sig, pad_newlines,
    parse_fn_scope, prev_sig, record_local_let_var_binding, render_tokens,
    render_tokens_single_line, render_tokens_trimmed, split_top_level_by_punct,
    split_top_level_semis, token_pos_or_eof,
};
use expr_passes::{
    collect_all_decls, desugar_dot_variants, desugar_matches, desugar_pipes,
    desugar_record_spreads,
};
use p1_surface::desugar_p1_surface_constructs;
use spec_handle_passes::{desugar_nary_conserves, desugar_top_level_handles_and_specs};

/// Deterministic surface-to-canonical Gift v1.0 desugarer.
///
/// Leaves already-canonical `.gift` source 100% untouched and rewrites ergonomic
/// surface constructs (pipes, inline pipe closures, or-patterns, guarded match
/// arms, leading-dot enum variants, and record spread updates) into canonical
/// Gift v1.0 syntax accepted by [`crate::parse`].
pub fn desugar_surface_gift(source: &str) -> Result<DesugarReport, String> {
    let (report, _meta) = desugar_surface_gift_with_meta(source)?;
    Ok(report)
}

/// Returns the number of N-ary (`>= 3` terms) `spec conserves` clauses
/// desugared in `source`, or `0` if none or if desugaring returns an error.
pub fn desugar_nary_conserves_count(source: &str) -> usize {
    desugar_surface_gift(source)
        .map(|r| r.nary_conserves_desugared)
        .unwrap_or(0)
}

/// Like [`desugar_surface_gift`], additionally returning recorded guard metadata
/// for downstream exhaustiveness checking.
pub fn desugar_surface_gift_with_meta(
    source: &str,
) -> Result<(DesugarReport, Vec<GuardedArmMeta>), String> {
    let mut stats = DesugarStats::default();
    let mut guard_meta = Vec::new();

    let mut current = source.to_string();
    let mut tokens = lex_lossless(&current)?;

    // Pass 0.5: Generic enum declarations (`type Outcome<T, E> = Ok | Err;`) & type-arg erasure
    let (after_gen_enums, changed_gen_enums) = desugar_generic_enums(&tokens, &mut stats)?;
    if changed_gen_enums {
        current = after_gen_enums;
        tokens = lex_lossless(&current)?;
    }

    // Pass 0.6: Top-level `handle Effect { fn op(...) { ... } }` & standalone top-level `spec` normalization
    let (after_handles, changed_handles) =
        desugar_top_level_handles_and_specs(&tokens, &mut stats)?;
    if changed_handles {
        current = after_handles;
        tokens = lex_lossless(&current)?;
    }

    // Pass 0.7: Gift P-1 22-keyword surface constructs -> canonical Gift v1.0 syntax
    // (leading-pipe / payload / semicolon-less enum `type`, `type Name(...)`, `type Name { ... }`,
    // `port`, `! Effect`, `Outcome<T, E>`, `bind`, `when`/`else`, `within`, `+=`/`-=`, `Ok(...)`, `?`).
    let (after_p1, changed_p1) = desugar_p1_surface_constructs(&tokens)?;
    if changed_p1 {
        current = after_p1;
        tokens = lex_lossless(&current)?;
    }

    let mut decls = collect_all_decls(&tokens);

    // Pass 1: Match arms (or-patterns, `when` guards, leading-dot patterns inside match)
    let (after_matches, changed_matches) =
        desugar_matches(&tokens, &decls, &mut stats, &mut guard_meta)?;
    if changed_matches {
        current = after_matches;
        tokens = lex_lossless(&current)?;
    }

    // Pass 2: Leading-dot enum variants in expressions (`.Variant` -> `EnumName.Variant`)
    let (after_dots, changed_dots) = desugar_dot_variants(&tokens, &decls, &mut stats)?;
    if changed_dots {
        current = after_dots;
        tokens = lex_lossless(&current)?;
    }

    // Collect generic record names before Pass 2.5 erases template decls, so Pass 6
    // monomorphized generic functions referencing `Boxed<Int>` / `Pair<Int, Bool>`
    // have their concrete generic record refs rewritten cleanly to `BoxedMonoInt` etc.
    let known_generic_records = collect_generic_record_names(&tokens);

    // Pass 2.5: Generic record declarations & explicit/inferred construction/annotation monomorphization
    let (after_gen_records, changed_gen_records) = desugar_generic_records(&tokens, &decls)?;
    if changed_gen_records {
        current = after_gen_records;
        tokens = lex_lossless(&current)?;
        decls = collect_all_decls(&tokens);
    }

    // Pass 3: Record spread functional updates (`Type { ..base, f: v }`)
    let (after_spreads, changed_spreads) = desugar_record_spreads(&tokens, &decls, &mut stats)?;
    if changed_spreads {
        current = after_spreads;
        tokens = lex_lossless(&current)?;
    }

    // Pass 4: Pipe operator (`lhs |> f`, `lhs |> f(a, b)`) and inline pipe closures (`lhs |> |x| expr`)
    let (after_pipes, changed_pipes) = desugar_pipes(&tokens, &mut stats)?;
    if changed_pipes {
        current = after_pipes;
        tokens = lex_lossless(&current)?;
    }

    // Pass 5: N-ary conservation (`spec conserves f1 + f2 + f3 [+ ...];`) inside `design` blocks
    let (after_nary, changed_nary) = desugar_nary_conserves(&tokens, &mut stats)?;
    if changed_nary {
        current = after_nary;
        tokens = lex_lossless(&current)?;
    }

    // Pass 6: Generic function & explicit/inferred type-argument call monomorphization
    // (fixed-point loop up to 4 iterations so nested/chained generic bodies fully converge)
    for _ in 0..4 {
        let (after_generics, changed_generics) = desugar_generic_functions(&tokens, &decls)?;
        if !changed_generics {
            break;
        }
        current = after_generics;
        tokens = lex_lossless(&current)?;
        if !known_generic_records.is_empty() {
            let (after_refs, changed_refs) =
                rewrite_concrete_generic_record_refs(&tokens, &known_generic_records);
            if changed_refs {
                current = after_refs;
                tokens = lex_lossless(&current)?;
            }
        }
    }

    Ok((
        DesugarReport {
            canonical_source: current,
            pipes_rewritten: stats.pipes_rewritten,
            closures_inlined: stats.closures_inlined,
            or_patterns_expanded: stats.or_patterns_expanded,
            record_spreads_expanded: stats.record_spreads_expanded,
            dot_variants_resolved: stats.dot_variants_resolved,
            guarded_arms_noted: stats.guarded_arms_noted,
            nary_conserves_desugared: stats.nary_conserves_desugared,
            generic_enums_desugared: stats.generic_enums_desugared,
            top_level_handles_desugared: stats.top_level_handles_desugared,
            top_level_specs_normalized: stats.top_level_specs_normalized,
        },
        guard_meta,
    ))
}


// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "../desugar/tests/desugar_tests.rs"]
mod tests;
