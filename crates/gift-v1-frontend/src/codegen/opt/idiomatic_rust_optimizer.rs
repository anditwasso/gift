// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Idiomatic, zero-copy Rust 2024 code quality optimizer for Gift-generated Rust code.
//!
//! Transforms Gift Rust IR functions into clippy-clean, zero-warning, `#![forbid(unsafe_code)]`
//! Rust 2024 source by inferring zero-copy borrows for read-only parameters, eliminating
//! redundant `.clone()` allocations, and attaching `#[must_use]` / `#[inline]` attributes.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Maximum body line count for automatic `#[inline]` insertion on pure helper functions.
const MAX_INLINE_BODY_LINES: usize = 8;

/// Intermediate representation of a single Gift-lowered Rust function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustFnIr {
    /// Function identifier.
    pub name: String,
    /// Whether the function is `pub`.
    pub is_pub: bool,
    /// Whether the function is effect-free / pure.
    pub is_pure: bool,
    /// Parameter list as `(param_name, rust_type, mutated)`.
    pub params: Vec<(String, String, bool)>,
    /// Return type (empty string or `"()"` denotes unit return).
    pub return_ty: String,
    /// Function body lines (without outer indentation).
    pub body_lines: Vec<String>,
}

/// Summary metrics and emitted Rust 2024 source produced by the optimizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizationReport {
    /// Total redundant `.clone()` calls removed across all functions.
    pub clones_eliminated: usize,
    /// Total read-only owned parameters rewritten to zero-copy borrows.
    pub borrows_inferred: usize,
    /// Total `#[must_use]` attributes inserted.
    pub must_use_added: usize,
    /// Total `#[inline]` attributes inserted.
    pub inline_added: usize,
    /// Complete, formatted, clippy-clean Rust 2024 module source.
    pub rust_source: String,
}

/// Emits a complete, zero-copy, clippy-clean Rust 2024 module from Gift function IR.
///
/// Rewrites read-only owned parameters (`String` -> `&str`, `Vec<T>` -> `&[T]`,
/// owned structs -> `&T`), eliminates unnecessary `.clone()` calls, inserts
/// `#[must_use]` on non-unit pure and `Result`-returning functions, and inserts
/// `#[inline]` on small pure helper functions (`<= 8` body lines).
#[must_use]
pub fn emit_idiomatic_rust_module(module_doc: &str, fns: &[RustFnIr]) -> OptimizationReport {
    let mut out = String::new();
    let mut clones_eliminated = 0usize;
    let mut borrows_inferred = 0usize;
    let mut must_use_added = 0usize;
    let mut inline_added = 0usize;

    emit_module_header(&mut out, module_doc);

    for func in fns {
        out.push('\n');

        let return_ty = func.return_ty.trim();
        let is_unit_return = returns_unit(return_ty);

        if (func.is_pure || returns_result(return_ty)) && !is_unit_return {
            out.push_str("#[must_use]\n");
            must_use_added += 1;
        }

        if func.is_pure && func.body_lines.len() <= MAX_INLINE_BODY_LINES {
            out.push_str("#[inline]\n");
            inline_added += 1;
        }

        let mut borrowed_params: BTreeSet<&str> = BTreeSet::new();
        let mut copy_params: BTreeSet<&str> = BTreeSet::new();
        let mut rendered_params = Vec::with_capacity(func.params.len());

        for (param_name, raw_ty, mutated) in &func.params {
            let trimmed_ty = raw_ty.trim();
            if *mutated {
                if trimmed_ty.starts_with("&mut ") {
                    rendered_params.push(format!("{param_name}: {trimmed_ty}"));
                } else {
                    rendered_params.push(format!("mut {param_name}: {trimmed_ty}"));
                }
            } else if let Some(borrowed_ty) = infer_read_only_borrow(trimmed_ty) {
                borrows_inferred += 1;
                borrowed_params.insert(param_name.as_str());
                rendered_params.push(format!("{param_name}: {borrowed_ty}"));
            } else {
                if trimmed_ty.starts_with('&') {
                    borrowed_params.insert(param_name.as_str());
                } else if is_copy_primitive(trimmed_ty) {
                    copy_params.insert(param_name.as_str());
                }
                rendered_params.push(format!("{param_name}: {trimmed_ty}"));
            }
        }

        let vis = if func.is_pub { "pub " } else { "" };
        let params_joined = rendered_params.join(", ");
        if is_unit_return {
            let _ = writeln!(out, "{vis}fn {}({params_joined}) {{", func.name);
        } else {
            let _ = writeln!(
                out,
                "{vis}fn {}({params_joined}) -> {return_ty} {{",
                func.name
            );
        }

        for raw_line in &func.body_lines {
            let trimmed_end = raw_line.trim_end();
            if trimmed_end.is_empty() {
                out.push('\n');
                continue;
            }
            let (optimized_line, removed) =
                eliminate_clones_in_line(trimmed_end, &borrowed_params, &copy_params);
            clones_eliminated += removed;
            let _ = writeln!(out, "    {optimized_line}");
        }

        out.push_str("}\n");
    }

    OptimizationReport {
        clones_eliminated,
        borrows_inferred,
        must_use_added,
        inline_added,
        rust_source: out,
    }
}

/// Writes module-level doc comments and `#![forbid(unsafe_code)]`.
fn emit_module_header(out: &mut String, module_doc: &str) {
    let trimmed_doc = module_doc.trim();
    if !trimmed_doc.is_empty() {
        for line in trimmed_doc.lines() {
            let clean = line.trim_end();
            if clean.is_empty() {
                out.push_str("//!\n");
            } else {
                let _ = writeln!(out, "//! {clean}");
            }
        }
        out.push('\n');
    }
    out.push_str("#![forbid(unsafe_code)]\n");
}

/// Returns `true` when the return type represents unit `()`.
fn returns_unit(return_ty: &str) -> bool {
    return_ty.is_empty() || return_ty == "()"
}

/// Returns `true` when the return type is a `Result`.
fn returns_result(return_ty: &str) -> bool {
    return_ty == "Result"
        || return_ty.starts_with("Result<")
        || return_ty.starts_with("std::result::Result<")
        || return_ty.starts_with("core::result::Result<")
}

/// Infers a zero-copy borrowed type for a read-only owned parameter type.
///
/// Returns `Some(borrowed_type)` when rewriting is idiomatic:
///
///   `String` / `std::string::String` -> `&str`
///
///   `Vec<T>` / `std::vec::Vec<T>` -> `&[T]`
///
///   Owned structs / nominal types `T` -> `&T`
///
/// Returns `None` for primitives, unit, and already-borrowed types.
fn infer_read_only_borrow(ty: &str) -> Option<String> {
    if ty == "String" || ty == "std::string::String" {
        return Some(String::from("&str"));
    }

    if let Some(inner) = strip_vec_inner(ty) {
        return Some(format!("&[{inner}]"));
    }

    if is_owned_struct_like(ty) {
        return Some(format!("&{ty}"));
    }

    None
}

/// Extracts `T` from `Vec<T>` or `std::vec::Vec<T>`.
fn strip_vec_inner(ty: &str) -> Option<&str> {
    let rest = ty
        .strip_prefix("Vec<")
        .or_else(|| ty.strip_prefix("std::vec::Vec<"))?;
    let inner = rest.strip_suffix('>')?.trim();
    if inner.is_empty() { None } else { Some(inner) }
}

/// Returns `true` for primitive `Copy` types that should be passed by value.
fn is_copy_primitive(ty: &str) -> bool {
    matches!(
        ty,
        "bool"
            | "char"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f32"
            | "f64"
            | "()"
            | "!"
    )
}

/// Returns `true` when `ty` looks like an owned nominal struct or collection type.
fn is_owned_struct_like(ty: &str) -> bool {
    if ty.is_empty()
        || is_copy_primitive(ty)
        || ty.starts_with('&')
        || ty.starts_with('(')
        || ty.starts_with('[')
        || ty.starts_with('*')
        || ty.starts_with("fn(")
        || ty.starts_with("impl ")
        || ty.starts_with("dyn ")
    {
        return false;
    }
    let base = ty.split('<').next().unwrap_or(ty);
    let last_segment = base.rsplit("::").next().unwrap_or(base);
    last_segment
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
}

/// Returns `true` if `byte` is valid inside a Rust ASCII identifier.
fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Returns `true` when `after` starts with a `.method` call known to require ownership or `&mut`.
fn is_mutating_or_consuming_method(after: &str) -> bool {
    let Some(rest) = after.strip_prefix('.') else {
        return false;
    };
    let end = rest
        .bytes()
        .position(|b| !is_ident_byte(b))
        .unwrap_or(rest.len());
    let method = &rest[..end];
    matches!(
        method,
        "push"
            | "push_str"
            | "pop"
            | "clear"
            | "sort"
            | "sort_by"
            | "sort_unstable"
            | "retain"
            | "extend"
            | "insert"
            | "remove"
            | "truncate"
            | "drain"
            | "swap"
            | "reverse"
            | "append"
            | "dedup"
            | "resize"
            | "split_off"
            | "into_iter"
            | "into_bytes"
            | "into_boxed_slice"
            | "make_ascii_uppercase"
            | "make_ascii_lowercase"
    )
}

/// Eliminates redundant `.clone()` calls from a single line of Rust code while
/// preserving string literals, comments, and mutating clone chains.
fn eliminate_clones_in_line(
    line: &str,
    borrowed_params: &BTreeSet<&str>,
    copy_params: &BTreeSet<&str>,
) -> (String, usize) {
    const CLONE_CALL: &str = ".clone()";

    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut eliminated = 0usize;
    let mut segment_start = 0usize;
    let mut i = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];

        if in_string {
            if b == b'\\' && i + 1 < bytes.len() && bytes[i + 1] < 0x80 {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        // Preserve char literal `'"'` so it does not toggle string mode.
        if b == b'\'' && i + 2 < bytes.len() && bytes[i + 1] == b'"' && bytes[i + 2] == b'\'' {
            i += 3;
            continue;
        }

        // Preserve line comments verbatim.
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            break;
        }

        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }

        if b == b'.' && line[i..].starts_with(CLONE_CALL) {
            out.push_str(&line[segment_start..i]);
            let after = &line[i + CLONE_CALL.len()..];

            let ident_start = find_trailing_ident_start(&out);
            let ident = &out[ident_start..];
            let preceded_by_member_or_path =
                ident_start > 0 && matches!(out.as_bytes()[ident_start - 1], b'.' | b':');

            let is_direct_borrowed =
                !ident.is_empty() && !preceded_by_member_or_path && borrowed_params.contains(ident);
            let is_direct_copy =
                !ident.is_empty() && !preceded_by_member_or_path && copy_params.contains(ident);

            let preceded_by_single_amp = ident_start > 0
                && out.as_bytes()[ident_start - 1] == b'&'
                && !(ident_start >= 2 && out.as_bytes()[ident_start - 2] == b'&');

            let followed_by_mutating = is_mutating_or_consuming_method(after);
            let followed_by_read_access = after.starts_with('[')
                || (after.starts_with('.')
                    && !followed_by_mutating
                    && after
                        .as_bytes()
                        .get(1)
                        .is_some_and(|ch| ch.is_ascii_alphabetic() || *ch == b'_'));

            if (is_direct_borrowed || is_direct_copy) && !followed_by_mutating {
                if is_direct_borrowed && preceded_by_single_amp {
                    out.remove(ident_start - 1);
                }
                eliminated += 1;
            } else if followed_by_read_access || preceded_by_single_amp {
                eliminated += 1;
            } else {
                out.push_str(CLONE_CALL);
            }

            i += CLONE_CALL.len();
            segment_start = i;
            continue;
        }

        i += 1;
    }

    out.push_str(&line[segment_start..]);
    (out, eliminated)
}

/// Finds the starting byte index of the trailing ASCII identifier in `text`.
fn find_trailing_ident_start(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut pos = bytes.len();
    while pos > 0 && is_ident_byte(bytes[pos - 1]) {
        pos -= 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_fn(
        name: &str,
        is_pub: bool,
        is_pure: bool,
        params: Vec<(&str, &str, bool)>,
        return_ty: &str,
        body_lines: Vec<&str>,
    ) -> RustFnIr {
        RustFnIr {
            name: String::from(name),
            is_pub,
            is_pure,
            params: params
                .into_iter()
                .map(|(p, ty, m)| (String::from(p), String::from(ty), m))
                .collect(),
            return_ty: String::from(return_ty),
            body_lines: body_lines.into_iter().map(String::from).collect(),
        }
    }

    #[test]
    fn infers_borrows_for_read_only_string_vec_and_struct() {
        let fns = vec![sample_fn(
            "summarize_ledger",
            true,
            true,
            vec![
                ("label", "String", false),
                ("entries", "Vec<u64>", false),
                ("state", "LedgerState", false),
                ("limit", "usize", false),
                ("scratch", "Vec<u64>", true),
            ],
            "usize",
            vec!["label.len() + entries.len() + state.count + limit + scratch.len()"],
        )];

        let report = emit_idiomatic_rust_module("Ledger summary helpers.", &fns);

        assert_eq!(report.borrows_inferred, 3);
        assert!(report.rust_source.contains("#![forbid(unsafe_code)]"));
        assert!(report.rust_source.contains("//! Ledger summary helpers."));
        assert!(report.rust_source.contains(
            "pub fn summarize_ledger(label: &str, entries: &[u64], state: &LedgerState, limit: usize, mut scratch: Vec<u64>) -> usize {"
        ));
    }

    #[test]
    fn eliminates_redundant_clones_and_preserves_strings_and_mutating_chains() {
        let fns = vec![sample_fn(
            "inspect_account",
            true,
            true,
            vec![
                ("owner", "String", false),
                ("items", "Vec<u64>", false),
                ("account", "Account", false),
                ("scale", "u64", false),
            ],
            "u64",
            vec![
                "let tag = \"owner.clone().len()\";",
                "// account.clone().balance",
                "let name_len = owner.clone().len() as u64;",
                "let first = items.clone()[0];",
                "let bal = account.clone().balance;",
                "let factor = scale.clone();",
                "let _ = helper(&owner.clone());",
                "let mut copy = local_vec.clone();",
                "copy.push(1);",
                "name_len + first + bal + factor + copy.len() as u64 + tag.len() as u64",
            ],
        )];

        let report = emit_idiomatic_rust_module("Account inspection.", &fns);

        assert_eq!(report.borrows_inferred, 3);
        assert_eq!(report.clones_eliminated, 5);
        assert!(
            report
                .rust_source
                .contains("let tag = \"owner.clone().len()\";")
        );
        assert!(report.rust_source.contains("// account.clone().balance"));
        assert!(
            report
                .rust_source
                .contains("let name_len = owner.len() as u64;")
        );
        assert!(report.rust_source.contains("let first = items[0];"));
        assert!(report.rust_source.contains("let bal = account.balance;"));
        assert!(report.rust_source.contains("let factor = scale;"));
        assert!(report.rust_source.contains("let _ = helper(owner);"));
        assert!(
            report
                .rust_source
                .contains("let mut copy = local_vec.clone();")
        );
    }

    #[test]
    fn inserts_must_use_and_inline_according_to_purity_return_and_size() {
        let small_pure = sample_fn(
            "add_fee",
            true,
            true,
            vec![("amount", "u64", false), ("fee", "u64", false)],
            "u64",
            vec!["amount.saturating_add(fee)"],
        );

        let large_pure = sample_fn(
            "complex_calc",
            false,
            true,
            vec![("x", "u64", false)],
            "u64",
            vec![
                "let a = x + 1;",
                "let b = a + 2;",
                "let c = b + 3;",
                "let d = c + 4;",
                "let e = d + 5;",
                "let f = e + 6;",
                "let g = f + 7;",
                "let h = g + 8;",
                "h",
            ],
        );

        let impure_result = sample_fn(
            "commit_tx",
            true,
            false,
            vec![("tx", "Transaction", false)],
            "Result<u64, String>",
            vec!["Ok(tx.clone().id)"],
        );

        let impure_unit = sample_fn(
            "log_event",
            false,
            false,
            vec![("msg", "String", false)],
            "()",
            vec!["let _ = msg.len();"],
        );

        let report = emit_idiomatic_rust_module(
            "Attribute insertion tests.",
            &[small_pure, large_pure, impure_result, impure_unit],
        );

        // small_pure: #[must_use] + #[inline]
        // large_pure (9 lines): #[must_use] only
        // impure_result: #[must_use] only
        // impure_unit: neither (and no `-> ()`)
        assert_eq!(report.must_use_added, 3);
        assert_eq!(report.inline_added, 1);
        assert_eq!(report.clones_eliminated, 1);
        assert_eq!(report.borrows_inferred, 2);
        assert!(
            report
                .rust_source
                .contains("#[must_use]\n#[inline]\npub fn add_fee")
        );
        assert!(report.rust_source.contains("#[must_use]\nfn complex_calc"));
        assert!(!report.rust_source.contains("#[inline]\nfn complex_calc"));
        assert!(report.rust_source.contains("#[must_use]\npub fn commit_tx"));
        assert!(report.rust_source.contains("\nfn log_event(msg: &str) {\n"));
        assert!(!report.rust_source.contains("-> ()"));
    }

    #[test]
    fn output_is_strictly_deterministic() {
        let fns = vec![
            sample_fn(
                "alpha",
                true,
                true,
                vec![("s", "String", false), ("xs", "Vec<i64>", false)],
                "usize",
                vec!["s.clone().len() + xs.clone().len()"],
            ),
            sample_fn(
                "beta",
                false,
                false,
                vec![("cfg", "crate::Config", false)],
                "Result<bool, String>",
                vec!["Ok(cfg.clone().enabled)"],
            ),
        ];

        let first = emit_idiomatic_rust_module("Determinism check.", &fns);
        let second = emit_idiomatic_rust_module("Determinism check.", &fns);

        assert_eq!(first, second);
        assert_eq!(first.borrows_inferred, 3);
        assert_eq!(first.clones_eliminated, 3);
        assert_eq!(first.must_use_added, 2);
        assert_eq!(first.inline_added, 1);
    }
}
