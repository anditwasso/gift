//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;

// ============================================================================
// Type Mapping & Identifier Sanitization Helpers
// ============================================================================

pub(super) fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(super) fn map_gift_ty_to_wit(raw_ty: &str) -> String {
    let trimmed = raw_ty.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((elem, _)) = inner.split_once(';') {
            return format!("list<{}>", map_gift_ty_to_wit(elem));
        }
    }
    if let Some(inner) = trimmed
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return format!("option<{}>", map_gift_ty_to_wit(inner));
    }
    if let Some(inner) = trimmed
        .strip_prefix("Vec<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return format!("list<{}>", map_gift_ty_to_wit(inner));
    }
    match trimmed {
        "Int" | "i64" | "i128" | "Decimal" => "s64".to_owned(),
        "u64" | "u128" | "Duration" | "Timestamp" => "u64".to_owned(),
        "i32" => "s32".to_owned(),
        "u32" | "usize" => "u32".to_owned(),
        "i16" => "s16".to_owned(),
        "u16" => "u16".to_owned(),
        "i8" => "s8".to_owned(),
        "u8" => "u8".to_owned(),
        "Bool" | "bool" => "bool".to_owned(),
        "String" | "Str" | "str" => "string".to_owned(),
        _ => "s64".to_owned(),
    }
}

pub(super) fn map_gift_ty_to_no_std_rust(raw_ty: &str) -> String {
    let trimmed = raw_ty.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((elem_str, count_str)) = inner.split_once(';') {
            let elem_ty = map_gift_ty_to_no_std_rust(elem_str);
            let count = count_str
                .trim()
                .replace('_', "")
                .parse::<usize>()
                .unwrap_or(1)
                .max(1);
            return format!("[{elem_ty}; {count}]");
        }
    }
    match trimmed {
        "Bool" | "bool" => "bool".to_owned(),
        "u8" => "u8".to_owned(),
        "i8" => "i8".to_owned(),
        "u16" => "u16".to_owned(),
        "i16" => "i16".to_owned(),
        "u32" => "u32".to_owned(),
        "i32" => "i32".to_owned(),
        "u64" | "Duration" | "Timestamp" => "u64".to_owned(),
        "Int" | "i64" | "i128" | "Decimal" => "i64".to_owned(),
        _ => "i64".to_owned(),
    }
}

pub(super) fn default_const_expr_for_rust_ty(rust_ty: &str, init_val: i64) -> String {
    if rust_ty.starts_with('[') && rust_ty.ends_with(']') {
        let inner = &rust_ty[1..rust_ty.len() - 1];
        if let Some((elem_ty, count_str)) = inner.split_once(';') {
            let elem_init = default_const_expr_for_rust_ty(elem_ty.trim(), 0);
            return format!("[{elem_init}; {}]", count_str.trim());
        }
    }
    match rust_ty {
        "bool" => {
            if init_val != 0 {
                "true".to_owned()
            } else {
                "false".to_owned()
            }
        }
        "u8" | "u16" | "u32" | "u64" => {
            let clamped = init_val.max(0);
            format!("{clamped}")
        }
        _ => format!("{init_val}"),
    }
}

pub(super) fn to_wit_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    let mut prev_lower = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower && !prev_sep {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            prev_sep = false;
        } else if !prev_sep {
            out.push('-');
            prev_sep = true;
            prev_lower = false;
        }
    }

    let trimmed = out.trim_matches('-').to_owned();
    let mut ident = if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    };

    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "p-");
    }

    if is_wit_keyword(&ident) {
        ident.push_str("-item");
    }
    ident
}

fn is_wit_keyword(s: &str) -> bool {
    matches!(
        s,
        "package"
            | "interface"
            | "world"
            | "record"
            | "variant"
            | "enum"
            | "flags"
            | "resource"
            | "func"
            | "type"
            | "use"
            | "import"
            | "export"
            | "include"
            | "with"
            | "as"
            | "from"
            | "static"
            | "constructor"
            | "borrow"
            | "own"
            | "list"
            | "option"
            | "result"
            | "tuple"
            | "future"
            | "stream"
            | "bool"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "s8"
            | "s16"
            | "s32"
            | "s64"
            | "f32"
            | "f64"
            | "char"
            | "string"
    )
}

pub(super) fn to_rust_snake(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    let mut prev_lower = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower && !prev_sep {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            prev_sep = false;
        } else if !prev_sep {
            out.push('_');
            prev_sep = true;
            prev_lower = false;
        }
    }

    let trimmed = out.trim_matches('_').to_owned();
    let mut ident = if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    };

    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "f_");
    }

    if is_rust_2024_keyword(&ident) {
        ident.push_str("_val");
    }
    ident
}

pub(super) fn to_rust_pascal(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut capitalize_next = true;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }

    let mut ident = if out.is_empty() {
        fallback.to_owned()
    } else {
        out
    };
    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "Gift");
    }
    ident
}

fn is_rust_2024_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    )
}

pub(super) fn unique_name(base: &str, sep: char, seen: &mut BTreeSet<String>) -> String {
    if seen.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut suffix: usize = 2;
    loop {
        let candidate = format!("{base}{sep}{suffix}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

pub(super) fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}
