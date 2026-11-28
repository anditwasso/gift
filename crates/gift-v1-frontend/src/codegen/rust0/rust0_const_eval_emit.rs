// SPDX-License-Identifier: MPL-2.0
// @spec(RUST0-MASTERPIECE-CONST-EVAL)
//! `const fn` Promotion, Compile-Time Constant Folding & Static Lookup Table Emitter.
//!
//! Upgrades eligible pure Zone A private/internal Rust functions emitted by the Gift
//! Stage 6A backend to `const fn` (`GATED_MECHANIZE`). Public API functions (`pub fn`)
//! are never silently promoted to `pub const fn` by default due to Rust's SemVer
//! const-stability promise (`EXPLICIT_HUMAN_CHOICE`). Also provides deterministic checked
//! integer constant folding and dense `0..N` static lookup-table emission with O(1)
//! bounds-checked indexing (`TABLE.get(idx).copied()`).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Specific reason why a function is ineligible for `const fn` promotion.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConstDisqualifier {
    /// Function carries a qualifier incompatible with `const fn` (e.g., `async`, `unsafe`, `extern`).
    IncompatibleQualifier(String),
    /// Function references a heap-allocating container, type, or allocation macro/method.
    HeapAllocation(String),
    /// Function uses trait-object dispatch (`dyn`), `impl Trait`, or generic trait bounds.
    TraitDispatch(String),
    /// Function uses a `for ... in ...` iterator loop instead of a `const`-safe `while` index loop.
    ForLoop,
    /// Function references an effect port, handler, host capability, or std I/O module.
    EffectPort(String),
    /// Function uses a non-const expression, operator, or calls a non-const function.
    NonConstOperation(String),
    /// Function is a reserved entrypoint or test harness (`main`, `#[test]`).
    ReservedEntrypoint(String),
    /// Public API function (`pub fn`) cannot be silently promoted to `pub const fn`
    /// due to Rust's SemVer const-stability promise (requires explicit human opt-in).
    PublicApiSemVer,
}

/// Static eligibility verdict for promoting a Rust function to `const fn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstEligibility {
    /// `true` when the function is safe to promote to `const fn`.
    pub eligible: bool,
    /// Deterministic sorted set of disqualifying reasons (empty iff `eligible == true`).
    pub disqualifiers: BTreeSet<ConstDisqualifier>,
}

impl ConstEligibility {
    /// Constructs an eligible verdict with zero disqualifiers.
    #[must_use]
    pub fn eligible() -> Self {
        Self {
            eligible: true,
            disqualifiers: BTreeSet::new(),
        }
    }

    /// Constructs an ineligible verdict with the given disqualifiers.
    #[must_use]
    pub fn ineligible(disqualifiers: BTreeSet<ConstDisqualifier>) -> Self {
        Self {
            eligible: disqualifiers.is_empty(),
            disqualifiers,
        }
    }

    /// Returns `true` when the function is eligible for `const fn` promotion.
    #[must_use]
    pub fn is_eligible(&self) -> bool {
        self.eligible
    }
}

/// Per-function audit record produced during [`promote_eligible_fns_to_const`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnPromotionEntry {
    /// Function identifier.
    pub fn_name: String,
    /// `true` if this pass rewrote `fn` to `const fn`.
    pub promoted: bool,
    /// `true` if the function was already declared `const fn` before this pass.
    pub already_const: bool,
    /// Eligibility verdict computed for this function.
    pub eligibility: ConstEligibility,
}

/// Summary report and transformed Rust source produced by [`promote_eligible_fns_to_const`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstPromotionReport {
    /// Transformed Rust source with eligible functions upgraded to `const fn`.
    pub rust_source: String,
    /// Function names newly promoted to `const fn`, in encounter order.
    pub promoted_fns: Vec<String>,
    /// Function names that were already `const fn`, in encounter order.
    pub already_const_fns: Vec<String>,
    /// Map from skipped (ineligible) function names to their disqualifiers.
    pub skipped_fns: BTreeMap<String, BTreeSet<ConstDisqualifier>>,
    /// Ordered per-function audit trail.
    pub entries: Vec<FnPromotionEntry>,
}

/// Heap-allocating or non-const container types banned from `const fn`.
const HEAP_TYPES: &[&str] = &[
    "Vec",
    "String",
    "Box",
    "BTreeMap",
    "BTreeSet",
    "VecDeque",
    "LinkedList",
    "BinaryHeap",
    "Rc",
    "Arc",
    "Cow",
    "PathBuf",
    "OsString",
    "CString",
    "ToString",
    "ToOwned",
];

/// Effect-port, host-adapter, and non-Zone-A capability identifiers banned from `const fn`.
const EFFECT_PORT_IDENTS: &[&str] = &[
    "EffectPort",
    "EffectHandler",
    "EffectHandlerTable",
    "HostAdapter",
    "Capability",
    "ClockPort",
    "AuditPort",
    "DbPort",
    "HttpPort",
    "NetPort",
    "FsPort",
    "RngPort",
    "ZoneB",
    "ZoneC",
];

/// Parameter names conventionally reserved for effect ports / handlers in Gift Rust-0 output.
const EFFECT_PARAM_NAMES: &[&str] = &["effect_port", "effects", "effect_handler", "port"];

/// Non-const `std::` / `alloc::` module path prefixes.
const NON_CONST_PATH_PREFIXES: &[&str] = &[
    "std::io",
    "std::fs",
    "std::net",
    "std::env",
    "std::time",
    "std::thread",
    "std::process",
    "std::sync",
    "std::collections",
    "alloc::vec",
    "alloc::string",
    "alloc::boxed",
    "alloc::collections",
];

/// Non-const macros banned from `const fn` bodies.
const NON_CONST_MACROS: &[&str] = &[
    "vec!",
    "format!",
    "println!",
    "eprintln!",
    "print!",
    "eprint!",
    "dbg!",
];

/// Non-const method calls banned from `const fn` bodies (prevents E0015 cross-pass collisions).
const NON_CONST_METHODS: &[&str] = &[
    ".min(",
    ".max(",
    ".clamp(",
    ".abs(",
    ".iter(",
    ".into_iter(",
    ".iter_mut(",
    ".collect",
    ".clone(",
    ".to_string(",
    ".to_owned(",
    ".push(",
    ".push_str(",
    ".insert(",
    ".get(",
    ".into_boxed_slice(",
    ".await",
];

/// Whitelist of primitive scalar types allowed in fail-closed `const fn` signatures.
const PRIMITIVE_SCALAR_TYPES: &[&str] = &[
    "bool", "i8", "i16", "i32", "i64", "i128", "u8", "u16", "u32", "u64", "u128", "isize", "usize",
    "char",
];

/// Rust keywords and built-in `Option::Some` pattern constructor that may precede `(`
/// without constituting a call to an unknown/external function.
const RUST_NON_CALL_IDENTS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "Some",
];

/// Verifies whether a pure Zone A Rust function is eligible for `const fn` promotion.
///
/// Checks both `fn_signature` and `fn_body` after stripping Rust comments and string/char
/// literals so prose inside comments or string constants never triggers false positives.
/// Rejects heap allocations (`Vec`, `String`, `Box`, `BTreeMap`, etc.), trait-object
/// dispatch (`dyn`, `impl Trait`, generic trait bounds), `for` loops (while permitting
/// `while` index loops and `loop`), effect ports, and non-const operations.
#[must_use]
pub fn is_const_fn_eligible(fn_signature: &str, fn_body: &str) -> ConstEligibility {
    let mut disqualifiers = BTreeSet::new();
    let sig = strip_comments_and_literals(fn_signature);
    let body = strip_comments_and_literals(fn_body);

    let sig_idents = extract_identifiers(&sig);
    let body_idents = extract_identifiers(&body);

    // 1. Incompatible qualifiers in signature.
    for kw in ["async", "unsafe", "extern"] {
        if sig_idents.contains(kw) {
            disqualifiers.insert(ConstDisqualifier::IncompatibleQualifier(kw.to_string()));
        }
    }

    // 2. Heap allocation types in signature or body.
    for ty in HEAP_TYPES {
        if sig_idents.contains(*ty) || body_idents.contains(*ty) {
            disqualifiers.insert(ConstDisqualifier::HeapAllocation((*ty).to_string()));
        }
    }

    // 3. Trait-object dispatch (`dyn`), `impl Trait`, or generic trait bounds.
    if sig_idents.contains("dyn") || body_idents.contains("dyn") {
        disqualifiers.insert(ConstDisqualifier::TraitDispatch("dyn".to_string()));
    }
    if sig_idents.contains("impl") {
        disqualifiers.insert(ConstDisqualifier::TraitDispatch("impl Trait".to_string()));
    }
    if sig_idents.contains("where") || has_generic_trait_bound(&sig) {
        disqualifiers.insert(ConstDisqualifier::TraitDispatch(
            "generic trait bound".to_string(),
        ));
    }

    // 4. `for` loops are not const-stable (`while` index loops are allowed).
    if body_idents.contains("for") {
        disqualifiers.insert(ConstDisqualifier::ForLoop);
    }

    // 5. Effect ports, handlers, and host I/O paths.
    for ident in EFFECT_PORT_IDENTS {
        if sig_idents.contains(*ident) || body_idents.contains(*ident) {
            disqualifiers.insert(ConstDisqualifier::EffectPort((*ident).to_string()));
        }
    }
    for param_name in EFFECT_PARAM_NAMES {
        if has_param_name(&sig, param_name) {
            disqualifiers.insert(ConstDisqualifier::EffectPort((*param_name).to_string()));
        }
    }
    for prefix in NON_CONST_PATH_PREFIXES {
        if sig.contains(prefix) || body.contains(prefix) {
            disqualifiers.insert(ConstDisqualifier::EffectPort((*prefix).to_string()));
        }
    }

    // 6. Non-const macros, method calls, try `?`, and closures.
    for mac in NON_CONST_MACROS {
        if body.contains(mac) {
            if *mac == "vec!" || *mac == "format!" {
                disqualifiers.insert(ConstDisqualifier::HeapAllocation((*mac).to_string()));
            } else {
                disqualifiers.insert(ConstDisqualifier::NonConstOperation((*mac).to_string()));
            }
        }
    }
    for method in NON_CONST_METHODS {
        if body.contains(method) {
            if *method == ".to_string("
                || *method == ".to_owned("
                || *method == ".push("
                || *method == ".push_str("
                || *method == ".insert("
                || *method == ".into_boxed_slice("
                || *method == ".collect"
            {
                disqualifiers.insert(ConstDisqualifier::HeapAllocation((*method).to_string()));
            } else {
                disqualifiers.insert(ConstDisqualifier::NonConstOperation((*method).to_string()));
            }
        }
    }
    if body.contains('?') {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "try operator ?".to_string(),
        ));
    }
    if has_closure_syntax(&body) {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation("closure".to_string()));
    }

    // 7. Fail-closed signature check: ALL parameters and return type must be primitive scalar types.
    check_primitive_scalar_signature(&sig, &mut disqualifiers);

    // 8. Fail-closed method call check: ONLY primitive `wrapping_*`/`checked_*`/`saturating_*` allowed.
    for method in find_disallowed_method_calls(&body) {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(format!(
            "non-const method `.{method}(`"
        )));
    }

    // 9. Fail-closed call check: ZERO calls to unknown/external functions.
    for callee in find_unknown_fn_calls(&body) {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(format!(
            "calls unknown/external fn `{callee}`"
        )));
    }

    ConstEligibility::ineligible(disqualifiers)
}

/// Scans top-level Rust functions in `rust_source` and promotes eligible private/internal
/// functions (`fn`, `pub(crate) fn`, `pub(super) fn`) to `const fn` by default.
///
/// Delegates to [`promote_eligible_fns_to_const_with_policy(rust_source, true, true)`],
/// ensuring bare `pub fn` items are never silently promoted to `pub const fn` (Rust SemVer
/// const-stability promise).
#[must_use]
pub fn promote_eligible_fns_to_const(rust_source: &str) -> ConstPromotionReport {
    promote_eligible_fns_to_const_with_policy(rust_source, true, true)
}

/// Scans top-level Rust functions in `rust_source` and promotes eligible functions to
/// `const fn` under an explicit visibility policy:
///
///   `allow_private`: when `true`, eligible private / `pub(crate)` / `pub(super)` helpers
///   are auto-promoted to `const fn`.
///
///   `forbid_pub`: when `true`, bare `pub fn` items are disqualified with
///   [`ConstDisqualifier::PublicApiSemVer`] and never silently promoted to `pub const fn`.
///
/// Preserves all attributes, doc comments, and formatting verbatim. Performs a
/// deterministic fixed-point call-graph check so a function calling an ineligible
/// top-level function in the same module is never promoted to `const fn`. Skips
/// `fn main()`, `#[test]` functions, already-`const fn` items, and items nested
/// inside `trait`, `impl`, or `mod` blocks.
#[must_use]
pub fn promote_eligible_fns_to_const_with_policy(
    rust_source: &str,
    allow_private: bool,
    forbid_pub: bool,
) -> ConstPromotionReport {
    let parsed_fns = scan_top_level_fns(rust_source);
    let mut eligibility_by_idx: Vec<ConstEligibility> = Vec::with_capacity(parsed_fns.len());
    let mut non_const_names: BTreeSet<String> = BTreeSet::new();

    for item in &parsed_fns {
        if item.already_const {
            eligibility_by_idx.push(ConstEligibility::eligible());
            continue;
        }
        let mut elig = is_const_fn_eligible(&item.signature, &item.body);
        if item.name == "main" {
            elig.disqualifiers
                .insert(ConstDisqualifier::ReservedEntrypoint("main".to_string()));
            elig.eligible = false;
        }
        if item.is_test {
            elig.disqualifiers
                .insert(ConstDisqualifier::ReservedEntrypoint("#[test]".to_string()));
            elig.eligible = false;
        }
        if item.is_public_api && forbid_pub {
            elig.disqualifiers
                .insert(ConstDisqualifier::PublicApiSemVer);
            elig.eligible = false;
        }
        if !item.is_public_api && !allow_private {
            elig.disqualifiers
                .insert(ConstDisqualifier::NonConstOperation(
                    "private const fn promotion disabled by policy".to_string(),
                ));
            elig.eligible = false;
        }
        if !elig.eligible {
            non_const_names.insert(item.name.clone());
        }
        eligibility_by_idx.push(elig);
    }

    // Fixed-point propagation: a const fn cannot call a non-const fn defined in this module.
    let mut changed = true;
    while changed {
        changed = false;
        for (idx, item) in parsed_fns.iter().enumerate() {
            if item.already_const || !eligibility_by_idx[idx].eligible {
                continue;
            }
            let stripped_body = strip_comments_and_literals(&item.body);
            for callee in &non_const_names {
                if callee != &item.name && body_calls_fn(&stripped_body, callee) {
                    eligibility_by_idx[idx].disqualifiers.insert(
                        ConstDisqualifier::NonConstOperation(format!(
                            "calls non-const fn `{callee}`"
                        )),
                    );
                    eligibility_by_idx[idx].eligible = false;
                    changed = true;
                }
            }
            if !eligibility_by_idx[idx].eligible {
                non_const_names.insert(item.name.clone());
            }
        }
    }

    let mut promoted_fns = Vec::new();
    let mut already_const_fns = Vec::new();
    let mut skipped_fns = BTreeMap::new();
    let mut entries = Vec::with_capacity(parsed_fns.len());
    let mut insertion_offsets: Vec<usize> = Vec::new();

    for (idx, item) in parsed_fns.into_iter().enumerate() {
        let elig = eligibility_by_idx[idx].clone();
        if item.already_const {
            already_const_fns.push(item.name.clone());
            entries.push(FnPromotionEntry {
                fn_name: item.name,
                promoted: false,
                already_const: true,
                eligibility: elig,
            });
        } else if elig.eligible {
            insertion_offsets.push(item.fn_kw_offset);
            promoted_fns.push(item.name.clone());
            entries.push(FnPromotionEntry {
                fn_name: item.name,
                promoted: true,
                already_const: false,
                eligibility: elig,
            });
        } else {
            skipped_fns.insert(item.name.clone(), elig.disqualifiers.clone());
            entries.push(FnPromotionEntry {
                fn_name: item.name,
                promoted: false,
                already_const: false,
                eligibility: elig,
            });
        }
    }

    let rust_source_out = apply_const_insertions(rust_source, &insertion_offsets);
    ConstPromotionReport {
        rust_source: rust_source_out,
        promoted_fns,
        already_const_fns,
        skipped_fns,
        entries,
    }
}

/// Promotes a dense `0..N` constant match table into a static Rust array and O(1)
/// bounds-checked lookup helper (`TABLE.get(idx).copied()`).
///
/// Returns `None` if:
///
///   `table_name` is not a valid Rust identifier;
///
///   `elem_ty` is empty or contains non-const/heap types;
///
///   `entries` is empty, contains duplicate indices, has gaps outside `0..N`, or
///   contains empty/non-const value expressions.
#[must_use]
pub fn emit_const_lookup_table(
    table_name: &str,
    elem_ty: &str,
    entries: &[(usize, String)],
) -> Option<String> {
    let name = table_name.trim();
    let ty = elem_ty.trim();
    if !is_valid_rust_ident(name) || ty.is_empty() || entries.is_empty() {
        return None;
    }

    let stripped_ty = strip_comments_and_literals(ty);
    let ty_idents = extract_identifiers(&stripped_ty);
    for banned in HEAP_TYPES {
        if ty_idents.contains(*banned) {
            return None;
        }
    }
    if ty_idents.contains("dyn") || ty_idents.contains("impl") {
        return None;
    }

    let mut ordered: BTreeMap<usize, &str> = BTreeMap::new();
    for (idx, expr) in entries {
        let trimmed = expr.trim();
        if trimmed.is_empty() {
            return None;
        }
        let expr_clean = strip_comments_and_literals(trimmed);
        let expr_idents = extract_identifiers(&expr_clean);
        for banned in HEAP_TYPES {
            if expr_idents.contains(*banned) {
                return None;
            }
        }
        for mac in NON_CONST_MACROS {
            if expr_clean.contains(mac) {
                return None;
            }
        }
        if ordered.insert(*idx, trimmed).is_some() {
            return None;
        }
    }

    let len = ordered.len();
    for expected in 0..len {
        if !ordered.contains_key(&expected) {
            return None;
        }
    }

    let lookup_fn_name = format!("lookup_{}", to_lower_snake(name));
    let mut out = String::new();
    let _ = writeln!(out, "pub const {name}: [{ty}; {len}] = [");
    for idx in 0..len {
        if let Some(val) = ordered.get(&idx) {
            let _ = writeln!(out, "    {val},");
        }
    }
    let _ = writeln!(out, "];");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(out, "#[inline]");
    let _ = writeln!(
        out,
        "pub fn {lookup_fn_name}(idx: usize) -> Option<{ty}> {{"
    );
    let _ = writeln!(out, "    {name}.get(idx).copied()");
    let _ = writeln!(out, "}}");

    Some(out)
}

/// Evaluates a pure integer constant expression at compile time using checked `i128`
/// arithmetic (supporting `+`, `-`, `*`, `/`, `%`, unary `-`, parentheses, and `_`
/// digit separators). Returns `None` on syntax errors, division by zero, or overflow.
#[must_use]
pub fn fold_const_int_expr(expr: &str) -> Option<i128> {
    let tokens = tokenize_int_expr(expr)?;
    if tokens.is_empty() {
        return None;
    }
    let mut pos = 0usize;
    let value = parse_add_sub(&tokens, &mut pos)?;
    if pos == tokens.len() {
        Some(value)
    } else {
        None
    }
}

/// Parsed top-level function metadata for source-preserving `const` insertion.
#[derive(Debug, Clone)]
struct ParsedTopLevelFn {
    name: String,
    fn_kw_offset: usize,
    already_const: bool,
    is_public_api: bool,
    is_test: bool,
    signature: String,
    body: String,
}

/// Scans `src` for top-level `fn` definitions (brace depth 0) and records exact byte
/// offsets of each `fn` keyword along with signature, body, and `#[test]` status.
fn scan_top_level_fns(src: &str) -> Vec<ParsedTopLevelFn> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut line_start = 0usize;
    let mut pending_is_test = false;

    while i < len {
        // Skip comments and literals cleanly.
        if let Some(next_i) = skip_comment_or_literal(bytes, i) {
            i = next_i;
            continue;
        }

        let b = bytes[i];
        if b == b'\n' {
            i += 1;
            line_start = i;
            continue;
        }

        if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 {
            // Track `#[test]` attributes immediately preceding a top-level item.
            if b == b'#'
                && i + 1 < len
                && bytes[i + 1] == b'['
                && let Some(attr_end) = find_matching_delim(bytes, i + 1, b'[', b']')
            {
                let attr_text = &src[i..=attr_end];
                if attr_text.contains("test") {
                    pending_is_test = true;
                }
                i = attr_end + 1;
                continue;
            }

            // Detect `fn` keyword at word boundary.
            if b == b'f'
                && i + 2 <= len
                && &bytes[i..i + 2] == b"fn"
                && is_word_boundary(bytes, i, 2)
            {
                let fn_kw_offset = i;
                let prefix_slice = &src[line_start..fn_kw_offset];
                // Ensure `fn` is an item declaration, not a function pointer type `fn(...)`.
                if let Some((fn_name, name_end)) = parse_ident_after(src, i + 2)
                    && let Some((body_open, body_close)) = find_fn_body_braces(bytes, name_end)
                {
                    let sig_start = find_item_header_start(src, line_start, fn_kw_offset);
                    let signature = src[sig_start..body_open].trim().to_string();
                    let body = src[body_open..=body_close].to_string();
                    let stripped_prefix = strip_comments_and_literals(prefix_slice);
                    let prefix_idents = extract_identifiers(&stripped_prefix);
                    let already_const = prefix_idents.contains("const");
                    let is_public_api = has_bare_pub_visibility(&stripped_prefix);

                    out.push(ParsedTopLevelFn {
                        name: fn_name,
                        fn_kw_offset,
                        already_const,
                        is_public_api,
                        is_test: pending_is_test,
                        signature,
                        body,
                    });
                    pending_is_test = false;
                    i = body_close + 1;
                    continue;
                }
            }

            if b == b';' {
                pending_is_test = false;
            }
        }

        match b {
            b'{' => {
                if brace_depth == 0 {
                    pending_is_test = false;
                }
                brace_depth += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
            }
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }

    out
}

/// Returns `true` when `stripped_prefix` contains bare `pub` visibility
/// (i.e. `pub` NOT followed by `(...)` such as `pub(crate)` or `pub(super)`).
fn has_bare_pub_visibility(stripped_prefix: &str) -> bool {
    let bytes = stripped_prefix.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i + 3 <= len {
        if &bytes[i..i + 3] == b"pub" && is_word_boundary(bytes, i, 3) {
            let mut j = i + 3;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            return j >= len || bytes[j] != b'(';
        }
        i += 1;
    }
    false
}

/// Inserts `"const "` at each sorted byte offset in `rust_source`.
fn apply_const_insertions(rust_source: &str, offsets: &[usize]) -> String {
    if offsets.is_empty() {
        return rust_source.to_string();
    }
    let mut out = String::with_capacity(rust_source.len().saturating_add(offsets.len() * 6));
    let mut cursor = 0usize;
    for &offset in offsets {
        if offset >= cursor && offset <= rust_source.len() {
            out.push_str(&rust_source[cursor..offset]);
            out.push_str("const ");
            cursor = offset;
        }
    }
    out.push_str(&rust_source[cursor..]);
    out
}

/// Strips line comments, nested block comments, string/raw-string/byte-string literals,
/// and char literals from Rust source, replacing them with spaces so token boundaries stay intact.
fn strip_comments_and_literals(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;

    while i < len {
        if let Some(next_i) = skip_comment_or_literal(bytes, i) {
            out.push(' ');
            i = next_i;
        } else {
            let ch = src[i..].chars().next();
            if let Some(c) = ch {
                out.push(c);
                i += c.len_utf8();
            } else {
                break;
            }
        }
    }

    out
}

/// If `bytes[i..]` begins a Rust comment or string/char literal, returns the byte index
/// immediately past its end; otherwise returns `None`.
fn skip_comment_or_literal(bytes: &[u8], i: usize) -> Option<usize> {
    let len = bytes.len();
    if i >= len {
        return None;
    }

    // Line comment `// ...`
    if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
        let mut j = i + 2;
        while j < len && bytes[j] != b'\n' {
            j += 1;
        }
        return Some(j);
    }

    // Nested block comment `/* ... */`
    if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
        let mut j = i + 2;
        let mut depth = 1usize;
        while j + 1 < len && depth > 0 {
            if bytes[j] == b'/' && bytes[j + 1] == b'*' {
                depth += 1;
                j += 2;
            } else if bytes[j] == b'*' && bytes[j + 1] == b'/' {
                depth -= 1;
                j += 2;
            } else {
                j += 1;
            }
        }
        return Some(if depth == 0 { j } else { len });
    }

    // Raw string `r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`
    let raw_start = if bytes[i] == b'r' {
        Some(i + 1)
    } else if bytes[i] == b'b' && i + 1 < len && bytes[i + 1] == b'r' {
        Some(i + 2)
    } else {
        None
    };
    if let Some(mut j) = raw_start
        && (i == 0 || !is_ident_continue(bytes[i - 1]))
    {
        let mut hashes = 0usize;
        while j < len && bytes[j] == b'#' {
            hashes += 1;
            j += 1;
        }
        if j < len && bytes[j] == b'"' {
            j += 1;
            while j < len {
                if bytes[j] == b'"' {
                    let mut k = j + 1;
                    let mut matched = 0usize;
                    while matched < hashes && k < len && bytes[k] == b'#' {
                        matched += 1;
                        k += 1;
                    }
                    if matched == hashes {
                        return Some(k);
                    }
                }
                j += 1;
            }
            return Some(len);
        }
    }

    // Normal or byte string literal `"..."` / `b"..."`
    let str_quote = if bytes[i] == b'"' {
        Some(i)
    } else if bytes[i] == b'b'
        && i + 1 < len
        && bytes[i + 1] == b'"'
        && (i == 0 || !is_ident_continue(bytes[i - 1]))
    {
        Some(i + 1)
    } else {
        None
    };
    if let Some(q) = str_quote {
        let mut j = q + 1;
        while j < len {
            if bytes[j] == b'\\' {
                j = (j + 2).min(len);
            } else if bytes[j] == b'"' {
                return Some(j + 1);
            } else {
                j += 1;
            }
        }
        return Some(len);
    }

    // Char literal `'a'` or `'\n'` (must not swallow lifetimes like `'a` or `'static`).
    if bytes[i] == b'\'' {
        if i + 2 < len && bytes[i + 1] == b'\\' {
            let mut j = i + 3;
            while j < len && bytes[j] != b'\'' && bytes[j] != b'\n' {
                j += 1;
            }
            if j < len && bytes[j] == b'\'' {
                return Some(j + 1);
            }
        } else if i + 2 < len && bytes[i + 2] == b'\'' && bytes[i + 1] != b'\'' {
            return Some(i + 3);
        }
    }

    None
}

/// Extracts all ASCII Rust identifier tokens into a deterministic `BTreeSet`.
fn extract_identifiers(code: &str) -> BTreeSet<&str> {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut set = BTreeSet::new();
    let mut i = 0usize;
    while i < len {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            set.insert(&code[start..i]);
        } else {
            i += 1;
        }
    }
    set
}

/// Returns `true` iff `ty` is one of the allowed primitive scalar types.
fn is_primitive_scalar_type(ty: &str) -> bool {
    PRIMITIVE_SCALAR_TYPES.contains(&ty.trim())
}

/// Returns `true` iff `method` is a primitive `wrapping_*`, `checked_*`, or `saturating_*` method.
fn is_allowed_const_method(method: &str) -> bool {
    method.starts_with("wrapping_")
        || method.starts_with("checked_")
        || method.starts_with("saturating_")
}

/// Fail-closed signature verifier: ensures all parameters and the return type are
/// primitive scalar types (`bool`, `i8..i128`, `u8..u128`, `isize`, `usize`, `char`)
/// with no generic parameters.
fn check_primitive_scalar_signature(sig: &str, disqualifiers: &mut BTreeSet<ConstDisqualifier>) {
    let bytes = sig.as_bytes();
    let len = bytes.len();

    // Locate the `fn` keyword at a word boundary (skips visibility like `pub(crate)`).
    let mut fn_pos = None;
    let mut i = 0usize;
    while i + 2 <= len {
        if &bytes[i..i + 2] == b"fn" && is_word_boundary(bytes, i, 2) {
            fn_pos = Some(i);
            break;
        }
        i += 1;
    }
    let Some(fn_kw) = fn_pos else {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "unparseable fn signature".to_string(),
        ));
        return;
    };

    let Some((_fn_name, mut pos)) = parse_ident_after(sig, fn_kw + 2) else {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "missing fn name in signature".to_string(),
        ));
        return;
    };

    while pos < len && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    if pos < len && bytes[pos] == b'<' {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "generic fn parameters are not const-eligible".to_string(),
        ));
        if let Some(gen_end) = find_matching_delim(bytes, pos, b'<', b'>') {
            pos = gen_end + 1;
            while pos < len && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
        } else {
            return;
        }
    }

    if pos >= len || bytes[pos] != b'(' {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "missing parameter list in signature".to_string(),
        ));
        return;
    }
    let Some(close) = find_matching_delim(bytes, pos, b'(', b')') else {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "unclosed parameter list in signature".to_string(),
        ));
        return;
    };

    let params = sig[pos + 1..close].trim();
    if !params.is_empty() {
        for segment in split_top_level_commas(params) {
            let trimmed = segment.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((_lhs, rhs)) = trimmed.split_once(':') {
                let param_ty = rhs.trim();
                if !is_primitive_scalar_type(param_ty) {
                    disqualifiers.insert(ConstDisqualifier::NonConstOperation(format!(
                        "non-primitive parameter type `{param_ty}`"
                    )));
                }
            } else {
                disqualifiers.insert(ConstDisqualifier::NonConstOperation(format!(
                    "non-scalar parameter `{trimmed}`"
                )));
            }
        }
    }

    let after_params = sig[close + 1..].trim();
    if let Some(ret_rest) = after_params.strip_prefix("->") {
        let ret_ty = ret_rest.trim();
        if !is_primitive_scalar_type(ret_ty) {
            disqualifiers.insert(ConstDisqualifier::NonConstOperation(format!(
                "non-primitive return type `{ret_ty}`"
            )));
        }
    } else {
        disqualifiers.insert(ConstDisqualifier::NonConstOperation(
            "missing primitive scalar return type".to_string(),
        ));
    }
}

/// Splits `s` on commas at delimiter depth 0 (respecting `()`, `[]`, `{}`, `<>`).
fn split_top_level_commas(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b'<' => angle += 1,
            b'>' => angle = angle.saturating_sub(1),
            b',' if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

/// Scans a stripped Rust body for method calls (`.method(` or `.method::<`) and returns
/// any method names not in the primitive `wrapping_*`/`checked_*`/`saturating_*` whitelist.
fn find_disallowed_method_calls(body: &str) -> Vec<String> {
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut disallowed = Vec::new();
    let mut i = 0usize;
    while i < len {
        if bytes[i] == b'.' {
            let is_range_dot =
                (i + 1 < len && bytes[i + 1] == b'.') || (i > 0 && bytes[i - 1] == b'.');
            if !is_range_dot {
                let mut j = i + 1;
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && is_ident_start(bytes[j]) {
                    let m_start = j;
                    j += 1;
                    while j < len && is_ident_continue(bytes[j]) {
                        j += 1;
                    }
                    let method = &body[m_start..j];
                    let mut k = j;
                    while k < len && bytes[k].is_ascii_whitespace() {
                        k += 1;
                    }
                    let is_call = k < len
                        && (bytes[k] == b'('
                            || (bytes[k] == b':'
                                && k + 2 < len
                                && bytes[k + 1] == b':'
                                && bytes[k + 2] == b'<'));
                    if is_call && !is_allowed_const_method(method) {
                        disallowed.push(method.to_string());
                    }
                    i = j;
                    continue;
                }
            }
        }
        i += 1;
    }
    disallowed
}

/// Scans a stripped Rust body for free or path-qualified function calls (`foo(` or `foo::<`),
/// returning all called identifiers (fail-closed: zero unknown/external calls allowed).
fn find_unknown_fn_calls(body: &str) -> Vec<String> {
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut calls = Vec::new();
    let mut i = 0usize;
    while i < len {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let ident = &body[start..i];
            let mut j = i;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let is_call_syntax = j < len
                && (bytes[j] == b'('
                    || (bytes[j] == b':'
                        && j + 2 < len
                        && bytes[j + 1] == b':'
                        && bytes[j + 2] == b'<'));
            if is_call_syntax {
                let prev = prev_non_ws(bytes, start);
                if prev != Some(b'.') && !RUST_NON_CALL_IDENTS.contains(&ident) {
                    calls.push(ident.to_string());
                }
            }
        } else {
            i += 1;
        }
    }
    calls
}

/// Returns `true` if `sig` contains generic parameters with trait bounds (`<T: Bound>`).
fn has_generic_trait_bound(sig: &str) -> bool {
    let bytes = sig.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i] != b'(' {
        if bytes[i] == b'<' {
            let mut depth = 1usize;
            i += 1;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'<' => depth += 1,
                    b'>' => depth -= 1,
                    b':' => return true,
                    _ => {}
                }
                i += 1;
            }
            break;
        }
        i += 1;
    }
    false
}

/// Returns `true` if `sig` declares a parameter named `target` (e.g., `port: ...`).
fn has_param_name(sig: &str, target: &str) -> bool {
    let Some(open) = sig.find('(') else {
        return false;
    };
    let Some(close) = find_matching_delim(sig.as_bytes(), open, b'(', b')') else {
        return false;
    };
    let params = &sig[open + 1..close];
    for segment in params.split(',') {
        let trimmed = segment.trim();
        if let Some((lhs, _rhs)) = trimmed.split_once(':') {
            let name = lhs.trim().trim_start_matches("mut ").trim();
            if name == target {
                return true;
            }
        }
    }
    false
}

/// Detects closure syntax (`move |...` or `|x| ...`) while ignoring logical OR (`||`)
/// and bitwise OR (`a | b`).
fn has_closure_syntax(body: &str) -> bool {
    if body.contains("move |") || body.contains("move|") {
        return true;
    }
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        if bytes[i] == b'|' {
            // Check preceding non-whitespace character to distinguish closure start from bitwise/logical OR.
            let prev = prev_non_ws(bytes, i);
            let is_expr_start = matches!(prev, None | Some(b'(' | b',' | b'=' | b'{' | b';'));
            if is_expr_start {
                if i + 1 < len && bytes[i + 1] == b'|' {
                    return true;
                }
                // Look for closing `|` after identifier/type tokens without hitting `;` or `{`.
                let mut j = i + 1;
                while j < len && bytes[j] != b';' && bytes[j] != b'{' && bytes[j] != b'\n' {
                    if bytes[j] == b'|' {
                        return true;
                    }
                    j += 1;
                }
            }
        }
        i += 1;
    }
    false
}

/// Returns `true` if `stripped_body` invokes `callee(...)` as a function call.
fn body_calls_fn(stripped_body: &str, callee: &str) -> bool {
    let bytes = stripped_body.as_bytes();
    let needle = callee.as_bytes();
    let nlen = needle.len();
    if nlen == 0 || bytes.len() < nlen {
        return false;
    }
    let mut i = 0usize;
    while i + nlen <= bytes.len() {
        if &bytes[i..i + nlen] == needle && is_word_boundary(bytes, i, nlen) {
            let mut j = i + nlen;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len()
                && (bytes[j] == b'('
                    || (bytes[j] == b':' && j + 1 < bytes.len() && bytes[j + 1] == b':'))
            {
                // Ensure it is not a method call `.callee(`
                let prev = prev_non_ws(bytes, i);
                if prev != Some(b'.') {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn find_item_header_start(src: &str, line_start: usize, fn_kw_offset: usize) -> usize {
    let slice = &src[line_start..fn_kw_offset];
    let trimmed_len = slice.trim_start().len();
    fn_kw_offset - trimmed_len
}

fn parse_ident_after(src: &str, mut i: usize) -> Option<(String, usize)> {
    let bytes = src.as_bytes();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || !is_ident_start(bytes[i]) {
        return None;
    }
    let start = i;
    i += 1;
    while i < bytes.len() && is_ident_continue(bytes[i]) {
        i += 1;
    }
    Some((src[start..i].to_string(), i))
}

fn find_fn_body_braces(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut i = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while i < bytes.len() {
        if let Some(next_i) = skip_comment_or_literal(bytes, i) {
            i = next_i;
            continue;
        }
        match bytes[i] {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b';' if paren_depth == 0 && bracket_depth == 0 => return None,
            b'{' if paren_depth == 0 && bracket_depth == 0 => {
                let close = find_matching_delim(bytes, i, b'{', b'}')?;
                return Some((i, close));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_matching_delim(bytes: &[u8], open_idx: usize, open: u8, close: u8) -> Option<usize> {
    if open_idx >= bytes.len() || bytes[open_idx] != open {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        if let Some(next_i) = skip_comment_or_literal(bytes, i) {
            i = next_i;
            continue;
        }
        if bytes[i] == open {
            depth += 1;
        } else if bytes[i] == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn prev_non_ws(bytes: &[u8], idx: usize) -> Option<u8> {
    let mut j = idx;
    while j > 0 {
        j -= 1;
        if !bytes[j].is_ascii_whitespace() {
            return Some(bytes[j]);
        }
    }
    None
}

fn is_word_boundary(bytes: &[u8], start: usize, len: usize) -> bool {
    let before_ok = start == 0 || !is_ident_continue(bytes[start - 1]);
    let after_ok = start + len >= bytes.len() || !is_ident_continue(bytes[start + len]);
    before_ok && after_ok
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_valid_rust_ident(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return false;
    }
    bytes[1..].iter().all(|b| is_ident_continue(*b))
}

fn to_lower_snake(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len());
    for (idx, ch) in ident.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 && !out.ends_with('_') {
                let prev_lower = ident
                    .as_bytes()
                    .get(idx.saturating_sub(1))
                    .is_some_and(u8::is_ascii_lowercase);
                if prev_lower {
                    out.push('_');
                }
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IntToken {
    Num(i128),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    LParen,
    RParen,
}

fn tokenize_int_expr(expr: &str) -> Option<Vec<IntToken>> {
    let bytes = expr.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b.is_ascii_digit() {
            let mut val: i128 = 0;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i] != b'_' {
                    let digit = i128::from(bytes[i] - b'0');
                    val = val.checked_mul(10)?.checked_add(digit)?;
                }
                i += 1;
            }
            tokens.push(IntToken::Num(val));
            continue;
        }
        let tok = match b {
            b'+' => IntToken::Plus,
            b'-' => IntToken::Minus,
            b'*' => IntToken::Star,
            b'/' => IntToken::Slash,
            b'%' => IntToken::Percent,
            b'(' => IntToken::LParen,
            b')' => IntToken::RParen,
            _ => return None,
        };
        tokens.push(tok);
        i += 1;
    }
    Some(tokens)
}

fn parse_add_sub(tokens: &[IntToken], pos: &mut usize) -> Option<i128> {
    let mut acc = parse_mul_div(tokens, pos)?;
    while *pos < tokens.len() {
        match tokens[*pos] {
            IntToken::Plus => {
                *pos += 1;
                let rhs = parse_mul_div(tokens, pos)?;
                acc = acc.checked_add(rhs)?;
            }
            IntToken::Minus => {
                *pos += 1;
                let rhs = parse_mul_div(tokens, pos)?;
                acc = acc.checked_sub(rhs)?;
            }
            _ => break,
        }
    }
    Some(acc)
}

fn parse_mul_div(tokens: &[IntToken], pos: &mut usize) -> Option<i128> {
    let mut acc = parse_unary(tokens, pos)?;
    while *pos < tokens.len() {
        match tokens[*pos] {
            IntToken::Star => {
                *pos += 1;
                let rhs = parse_unary(tokens, pos)?;
                acc = acc.checked_mul(rhs)?;
            }
            IntToken::Slash => {
                *pos += 1;
                let rhs = parse_unary(tokens, pos)?;
                if rhs == 0 {
                    return None;
                }
                acc = acc.checked_div(rhs)?;
            }
            IntToken::Percent => {
                *pos += 1;
                let rhs = parse_unary(tokens, pos)?;
                if rhs == 0 {
                    return None;
                }
                acc = acc.checked_rem(rhs)?;
            }
            _ => break,
        }
    }
    Some(acc)
}

fn parse_unary(tokens: &[IntToken], pos: &mut usize) -> Option<i128> {
    if *pos >= tokens.len() {
        return None;
    }
    match tokens[*pos] {
        IntToken::Minus => {
            *pos += 1;
            parse_unary(tokens, pos)?.checked_neg()
        }
        IntToken::Plus => {
            *pos += 1;
            parse_unary(tokens, pos)
        }
        IntToken::LParen => {
            *pos += 1;
            let val = parse_add_sub(tokens, pos)?;
            if *pos < tokens.len() && tokens[*pos] == IntToken::RParen {
                *pos += 1;
                Some(val)
            } else {
                None
            }
        }
        IntToken::Num(n) => {
            *pos += 1;
            Some(n)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pure_zone_a_while_loop_is_const_eligible() {
        let sig = "pub fn sum_prefix(start: u64, limit: u64) -> u64";
        let body = r#"{
            // Comments mentioning Vec, .min(, or for loops must not disqualify this function.
            let mut acc: u64 = start;
            let mut i: u64 = 0;
            while i < limit {
                acc = acc.wrapping_add(i).saturating_add(1);
                i = i.wrapping_add(1);
            }
            acc
        }"#;
        let verdict = is_const_fn_eligible(sig, body);
        assert!(verdict.is_eligible());
        assert!(verdict.disqualifiers.is_empty());
    }

    #[test]
    fn test_fail_closed_blocks_e0015_methods_non_primitives_and_unknown_calls() {
        // E0015 cross-pass collision methods must be rejected.
        for expr in [
            "{ a.min(b) }",
            "{ a.max(b) }",
            "{ a.clamp(0, b) }",
            "{ a.abs() }",
            "{ a.clone() }",
        ] {
            let v = is_const_fn_eligible("pub fn f(a: i64, b: i64) -> i64", expr);
            assert!(!v.is_eligible(), "expected `{expr}` to be rejected");
        }

        // Non-primitive parameters and return types must be rejected (fail-closed).
        assert!(!is_const_fn_eligible("pub fn f(xs: &[u64; 8]) -> u64", "{ xs[0] }").is_eligible());
        assert!(!is_const_fn_eligible("pub fn f(o: Order) -> i64", "{ 0 }").is_eligible());
        assert!(
            !is_const_fn_eligible("pub fn f(x: u64) -> Option<u64>", "{ Some(x) }").is_eligible()
        );
        assert!(!is_const_fn_eligible("pub fn f(x: u64)", "{ let _ = x; }").is_eligible());

        // Unknown/external function calls and non-whitelisted methods must be rejected.
        assert!(
            !is_const_fn_eligible("pub fn f(x: i64) -> i64", "{ external_helper(x) }")
                .is_eligible()
        );
        assert!(
            !is_const_fn_eligible("pub fn f(x: i64, y: i64) -> i64", "{ std::cmp::min(x, y) }")
                .is_eligible()
        );
        assert!(!is_const_fn_eligible("pub fn f(x: i64) -> i64", "{ x.pow(2) }").is_eligible());
    }

    #[test]
    fn test_heap_alloc_for_loop_trait_obj_and_effects_are_rejected() {
        let sig_heap = "pub fn collect_names(items: Vec<String>) -> BTreeMap<u64, String>";
        let body_heap = "{ let mut out = BTreeMap::new(); out }";
        let v_heap = is_const_fn_eligible(sig_heap, body_heap);
        assert!(!v_heap.is_eligible());
        assert!(
            v_heap
                .disqualifiers
                .contains(&ConstDisqualifier::HeapAllocation("Vec".to_string()))
        );
        assert!(
            v_heap
                .disqualifiers
                .contains(&ConstDisqualifier::HeapAllocation("String".to_string()))
        );
        assert!(
            v_heap
                .disqualifiers
                .contains(&ConstDisqualifier::HeapAllocation("BTreeMap".to_string()))
        );

        let sig_dyn = "pub fn dispatch(h: &dyn AuditPort) -> u64";
        let body_dyn = "{ for i in 0..4 { let _ = i; } 0 }";
        let v_dyn = is_const_fn_eligible(sig_dyn, body_dyn);
        assert!(!v_dyn.is_eligible());
        assert!(
            v_dyn
                .disqualifiers
                .contains(&ConstDisqualifier::TraitDispatch("dyn".to_string()))
        );
        assert!(
            v_dyn
                .disqualifiers
                .contains(&ConstDisqualifier::EffectPort("AuditPort".to_string()))
        );
        assert!(v_dyn.disqualifiers.contains(&ConstDisqualifier::ForLoop));
    }

    #[test]
    fn test_promote_eligible_fns_and_call_graph_propagation() {
        let src = r#"#![forbid(unsafe_code)]

#[must_use]
#[inline]
fn private_fee_bps(amount: u64, bps: u64) -> u64 {
    amount.wrapping_mul(bps) / 10_000
}

pub(crate) fn crate_double(x: u64) -> u64 {
    x.wrapping_mul(2)
}

#[must_use]
#[inline]
pub fn public_fee_bps(amount: u64, bps: u64) -> u64 {
    amount.wrapping_mul(bps) / 10_000
}

pub const fn already_const_zero() -> u64 {
    0
}

pub fn alloc_log(tag: &str) -> String {
    tag.to_string()
}

pub fn caller_of_alloc(tag: &str) -> usize {
    alloc_log(tag).len()
}

pub fn main() {
    let _ = private_fee_bps(1000, 25);
}
"#;
        let report = promote_eligible_fns_to_const(src);
        assert_eq!(
            report.promoted_fns,
            vec!["private_fee_bps".to_string(), "crate_double".to_string()]
        );
        assert_eq!(
            report.already_const_fns,
            vec!["already_const_zero".to_string()]
        );
        assert!(
            report
                .skipped_fns
                .get("public_fee_bps")
                .is_some_and(|d| d.contains(&ConstDisqualifier::PublicApiSemVer))
        );
        assert!(report.skipped_fns.contains_key("alloc_log"));
        assert!(report.skipped_fns.contains_key("caller_of_alloc"));
        assert!(report.skipped_fns.contains_key("main"));
        assert!(report.rust_source.contains("const fn private_fee_bps("));
        assert!(
            report
                .rust_source
                .contains("pub(crate) const fn crate_double(")
        );
        assert!(report.rust_source.contains("pub fn public_fee_bps("));
        assert!(!report.rust_source.contains("pub const fn public_fee_bps("));
        assert!(report.rust_source.contains("pub fn alloc_log("));
        assert!(report.rust_source.contains("pub fn caller_of_alloc("));
        assert!(report.rust_source.contains("pub fn main()"));

        // Explicit opt-in policy (`forbid_pub = false`) allows promoting `pub fn`.
        let opt_in = promote_eligible_fns_to_const_with_policy(src, true, false);
        assert!(opt_in.promoted_fns.contains(&"public_fee_bps".to_string()));
        assert!(opt_in.rust_source.contains("pub const fn public_fee_bps("));

        // Disabling private promotion (`allow_private = false`) leaves private fns unpromoted.
        let no_priv = promote_eligible_fns_to_const_with_policy(src, false, true);
        assert!(no_priv.promoted_fns.is_empty());

        // Promotion pass must be idempotent.
        let second = promote_eligible_fns_to_const(&report.rust_source);
        assert!(second.promoted_fns.is_empty());
        assert_eq!(second.rust_source, report.rust_source);
    }

    #[test]
    fn test_emit_const_lookup_table_dense_success() {
        let entries = vec![
            (2, "500".to_string()),
            (0, "100".to_string()),
            (1, "250".to_string()),
        ];
        let emitted = emit_const_lookup_table("TIER_LIMITS", "u64", &entries);
        let Some(code) = emitted else {
            panic!("expected dense 0..3 table to emit");
        };
        assert!(code.contains("pub const TIER_LIMITS: [u64; 3] = ["));
        assert!(code.contains("    100,\n    250,\n    500,\n];"));
        assert!(code.contains("pub fn lookup_tier_limits(idx: usize) -> Option<u64>"));
        assert!(code.contains("TIER_LIMITS.get(idx).copied()"));
    }

    #[test]
    fn test_emit_const_lookup_table_rejects_sparse_duplicate_and_heap() {
        // Sparse gap: missing index 1.
        assert!(
            emit_const_lookup_table(
                "SPARSE",
                "u64",
                &[(0, "1".to_string()), (2, "3".to_string())]
            )
            .is_none()
        );
        // Duplicate index 0.
        assert!(
            emit_const_lookup_table("DUP", "u64", &[(0, "1".to_string()), (0, "2".to_string())])
                .is_none()
        );
        // Non-zero start.
        assert!(
            emit_const_lookup_table(
                "OFFSET",
                "u64",
                &[(1, "1".to_string()), (2, "2".to_string())]
            )
            .is_none()
        );
        // Heap element type.
        assert!(
            emit_const_lookup_table("NAMES", "String", &[(0, "String::new()".to_string())])
                .is_none()
        );
        // Invalid table name.
        assert!(emit_const_lookup_table("123BAD", "u64", &[(0, "1".to_string())]).is_none());
    }

    #[test]
    fn test_fold_const_int_expr_arithmetic_and_safety() {
        assert_eq!(fold_const_int_expr("10_000 + 25 * (4 - 2)"), Some(10_050));
        assert_eq!(fold_const_int_expr("-42 + 100 / 5"), Some(-22));
        assert_eq!(fold_const_int_expr("17 % 5"), Some(2));
        assert_eq!(fold_const_int_expr("10 / 0"), None);
        assert_eq!(fold_const_int_expr("10 + foo"), None);
    }

    #[test]
    fn test_test_attribute_and_effect_param_are_skipped() {
        let src = r#"#[test]
fn unit_check() {
    let x = 1 + 2;
    assert_eq!(x, 3);
}

pub fn emit_audit(port: &mut AuditSink, code: u32) -> u32 {
    code
}
"#;
        let report = promote_eligible_fns_to_const(src);
        assert!(report.promoted_fns.is_empty());
        assert!(report.skipped_fns.contains_key("unit_check"));
        assert!(report.skipped_fns.contains_key("emit_audit"));
        assert!(!report.rust_source.contains("const fn unit_check"));
        assert!(!report.rust_source.contains("const fn emit_audit"));
    }
}
