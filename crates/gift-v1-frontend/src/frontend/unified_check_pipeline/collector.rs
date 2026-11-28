//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::diagnostic_catalog_ssot::{ERR_E_SYN_UNEXPECTED_TOKEN, ERR_E_TYP_NON_EXHAUSTIVE_MATCH};

const ERR_PREFIX_E_CHK: &str = "E-CHK-";
const ERR_PREFIX_E_COL: &str = "E-COL-";
const ERR_PREFIX_E_EFF: &str = "E-EFF-";
const ERR_E_EFF_CONTAINMENT: &str = "E-EFF-CONTAINMENT";
const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
const ERR_E_LEX_UNEXPECTED: &str = "E-LEX-UNEXPECTED";
const ERR_PREFIX_E_LIT: &str = "E-LIT-";
const ERR_E_MOD_UNKNOWN_STD: &str = "E-MOD-UNKNOWN-STD";
const ERR_E_MOD_UNKNOWN_SYMBOL: &str = "E-MOD-UNKNOWN-SYMBOL";
const ERR_PREFIX_E_MUT: &str = "E-MUT-";
const ERR_PREFIX_E_OWN: &str = "E-OWN-";
const ERR_PREFIX_E_PAR: &str = "E-PAR-";
const ERR_E_PAR_UNEXPECTED: &str = "E-PAR-UNEXPECTED";
const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
const ERR_E_PKG_UNKNOWN_MODULE: &str = "E-PKG-UNKNOWN-MODULE";
const ERR_PREFIX_E_SCOPE: &str = "E-SCOPE-";
const ERR_PREFIX_E_SYN: &str = "E-SYN-";
const ERR_E_SYN_UNEXPECTED_CHAR: &str = "E-SYN-UNEXPECTED-CHAR";
const ERR_PREFIX_E_TYP: &str = "E-TYP-";
const ERR_PREFIX_E_TYPE: &str = "E-TYPE-";
const ERR_PREFIX_E_VER: &str = "E-VER-";
use std::collections::BTreeSet;

use crate::diagnostics_constitution::lookup_code;

use super::DeepCheckFinding;

// ============================================================================
// Finding Collector & Constitutional Normalization
// ============================================================================

pub(super) struct FindingCollector {
    seen: BTreeSet<(String, usize, usize)>,
    items: Vec<DeepCheckFinding>,
}

impl FindingCollector {
    pub(super) fn new() -> Self {
        Self {
            seen: BTreeSet::new(),
            items: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, code: &str, line: usize, col: usize, message: impl Into<String>) {
        let safe_line = line.max(1);
        let safe_col = col.max(1);
        let key = (code.to_string(), safe_line, safe_col);
        if !self.seen.insert(key) {
            return;
        }
        let (plain_explanation, fix_hint) = resolve_constitution_guidance(code);
        self.items.push(DeepCheckFinding {
            code: code.to_string(),
            line: safe_line,
            col: safe_col,
            message: message.into(),
            plain_explanation,
            fix_hint,
        });
    }

    pub(super) fn into_sorted_findings(mut self) -> Vec<DeepCheckFinding> {
        self.items.sort_by(|a, b| {
            a.line
                .cmp(&b.line)
                .then_with(|| a.col.cmp(&b.col))
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| a.message.cmp(&b.message))
        });
        self.items
    }
}

/// Map frontend-internal diagnostic aliases onto canonical Gift v1.0 65-code
/// catalog identifiers when an exact canonical counterpart exists.
pub(super) fn normalize_diagnostic_code(raw: &str) -> &str {
    if lookup_code(raw).is_some() {
        return raw;
    }
    match raw {
        ERR_E_PAT_NON_EXHAUSTIVE => ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
        ERR_E_EFF_PURE_VIOLATION => ERR_E_EFF_CONTAINMENT,
        ERR_E_MOD_UNKNOWN_STD | ERR_E_MOD_UNKNOWN_SYMBOL => ERR_E_PKG_UNKNOWN_MODULE,
        ERR_E_LEX_UNEXPECTED => ERR_E_SYN_UNEXPECTED_CHAR,
        ERR_E_PAR_UNEXPECTED => ERR_E_SYN_UNEXPECTED_TOKEN,
        _ => raw,
    }
}

fn resolve_constitution_guidance(code: &str) -> (String, String) {
    if let Some(spec) = lookup_code(code) {
        return (
            spec.plain_explanation.to_string(),
            spec.fix_hint.to_string(),
        );
    }
    let (explanation, hint) = if code.starts_with(ERR_PREFIX_E_SYN) {
        (
            "The source code violates Gift v1.0 syntax rules.",
            "Fix the highlighted token or punctuation so it matches Gift v1.0 grammar.",
        )
    } else if code.starts_with(ERR_PREFIX_E_TYP) {
        (
            "The expression or declaration does not satisfy Gift v1.0 static type rules.",
            "Align the expression type, variant, or field name with its declared type.",
        )
    } else if code.starts_with(ERR_PREFIX_E_PAR) {
        (
            "The construct violates Gift v1.0 pure-value (MVS-2A) or structured loop-control paradigm rules.",
            "Keep mutable slots and `break`/`continue` inside bounded `for` loops and use pure value receivers.",
        )
    } else if code.starts_with(ERR_PREFIX_E_EFF) {
        (
            "An effectful operation crossed a boundary that does not permit that effect.",
            "Declare the effect in a `with` clause, handle it locally, or isolate it in Zone C.",
        )
    } else if code.starts_with(ERR_PREFIX_E_OWN) {
        (
            "The operation violates Gift v1.0 ownership, memory-safety, or stack-bound guarantees.",
            "Keep data safely owned, remove raw pointers or unsafe blocks, and bound call depth.",
        )
    } else if code.starts_with(ERR_PREFIX_E_VER) {
        (
            "A static verification, termination, or conservation requirement could not be proven.",
            "Add explicit bounds or balance state updates so the specification holds on all paths.",
        )
    } else if code.starts_with(ERR_PREFIX_E_COL) {
        (
            "The collection usage violates Gift v1.0 determinism or bounds rules.",
            "Use deterministic ordered collections such as `BTreeMap` or `BTreeSet`.",
        )
    } else if code.starts_with(ERR_PREFIX_E_LIT) {
        (
            "The literal format is invalid or ambiguous under Gift v1.0 rules.",
            "Use exact SI duration suffixes (`ms`, `s`, `m`, `h`) or fixed-scale decimals (`10.50d`).",
        )
    } else if code.starts_with(ERR_PREFIX_E_CHK) {
        (
            "Static type, symbol, or match-exhaustiveness checking failed.",
            "Resolve undefined type names, align expression types, or cover all enum variants.",
        )
    } else if code.starts_with(ERR_PREFIX_E_MUT) {
        (
            "Mutating external function parameters violates Gift v1.0 value-purity rules.",
            "Copy into a local `var` slot or return a new value instead of mutating a parameter.",
        )
    } else if code.starts_with(ERR_PREFIX_E_SCOPE) {
        (
            "A parameter or local binding shadows an owning entity/design state field (FE-03).",
            "Rename the parameter or local variable so it does not collide with any state field.",
        )
    } else if code.starts_with(ERR_PREFIX_E_TYPE) {
        (
            "A boundary declaration omits an explicit parameter or return type signature (FE-04).",
            "Annotate every parameter with `: Type` and declare an explicit `-> ReturnType`.",
        )
    } else {
        (
            "A Gift v1.0 static check rejected this construct.",
            "Review the diagnostic message and update the highlighted line.",
        )
    };
    (explanation.to_string(), hint.to_string())
}
