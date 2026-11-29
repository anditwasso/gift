//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

// ============================================================================
// Gift Type Parsing & Naming Helpers
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ParsedType {
    Int,
    UInt,
    Float,
    Decimal,
    Bool,
    Str,
    Bytes,
    Duration,
    Unit,
    Option(Box<ParsedType>),
    List(Box<ParsedType>),
    Map(Box<ParsedType>, Box<ParsedType>),
    Result(Box<ParsedType>, Box<ParsedType>),
    Fn {
        params: Vec<ParsedType>,
        ret: Box<ParsedType>,
    },
    Generic(String),
    Named(String),
}

pub(super) fn parse_gift_type(raw: &str, generics: &[String]) -> ParsedType {
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" || s == "Void" || s == "void" {
        return ParsedType::Unit;
    }

    // Slice / array syntax `[T]`
    if let Some(inner) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        return ParsedType::List(Box::new(parse_gift_type(inner, generics)));
    }

    // Function type syntax: `Fn(A, B) -> C`, `fn(A, B) -> C`, or `(A, B) -> C`
    if let Some(fn_ty) = parse_fn_type(s, generics) {
        return fn_ty;
    }

    // Parameterized types: Option<T>, List<T>, Vec<T>, Map<K, V>, Result<T, E>
    if s.ends_with('>')
        && let Some(lt_idx) = s.find('<')
    {
        let head = s[..lt_idx].trim();
        let inner = &s[lt_idx + 1..s.len() - 1];
        let args = split_top_level_comma(inner);
        match head {
            "Option" | "Optional" if args.len() == 1 => {
                return ParsedType::Option(Box::new(parse_gift_type(&args[0], generics)));
            }
            "List" | "Vec" | "Seq" | "Array" if args.len() == 1 => {
                return ParsedType::List(Box::new(parse_gift_type(&args[0], generics)));
            }
            "Map" | "BTreeMap" | "Dict" if args.len() == 2 => {
                return ParsedType::Map(
                    Box::new(parse_gift_type(&args[0], generics)),
                    Box::new(parse_gift_type(&args[1], generics)),
                );
            }
            "Result" if args.len() == 2 => {
                return ParsedType::Result(
                    Box::new(parse_gift_type(&args[0], generics)),
                    Box::new(parse_gift_type(&args[1], generics)),
                );
            }
            _ => {}
        }
    }

    if generics.iter().any(|g| g == s) {
        return ParsedType::Generic(s.to_string());
    }

    match s {
        "Int" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize" => ParsedType::Int,
        "UInt" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => ParsedType::UInt,
        "Float" | "f32" | "f64" => ParsedType::Float,
        "Decimal" | "Money" => ParsedType::Decimal,
        "Bool" | "bool" => ParsedType::Bool,
        "Str" | "String" | "str" | "Text" => ParsedType::Str,
        "Bytes" | "ByteBuf" => ParsedType::Bytes,
        "Duration" | "Timestamp" => ParsedType::Duration,
        _ => ParsedType::Named(s.to_string()),
    }
}

fn parse_fn_type(s: &str, generics: &[String]) -> Option<ParsedType> {
    let (explicit_fn, rest) = if let Some(after) = s.strip_prefix("Fn") {
        (true, after.trim_start())
    } else if let Some(after) = s.strip_prefix("fn") {
        (true, after.trim_start())
    } else {
        (false, s)
    };

    if !rest.starts_with('(') {
        return None;
    }

    let mut paren_depth: usize = 0;
    let mut close_idx: Option<usize> = None;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '(' => paren_depth += 1,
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

    let close = close_idx?;
    let params_raw = rest.get(1..close)?.trim();
    let after_paren = rest.get(close + 1..)?.trim();

    let ret = if let Some(ret_raw) = after_paren.strip_prefix("->") {
        parse_gift_type(ret_raw.trim(), generics)
    } else if explicit_fn && after_paren.is_empty() {
        ParsedType::Unit
    } else {
        return None;
    };

    let params = if params_raw.is_empty() {
        Vec::new()
    } else {
        split_top_level_comma(params_raw)
            .into_iter()
            .map(|p| parse_gift_type(&p, generics))
            .collect()
    };

    Some(ParsedType::Fn {
        params,
        ret: Box::new(ret),
    })
}

fn split_top_level_comma(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut angle: usize = 0;
    let mut paren: usize = 0;
    let mut bracket: usize = 0;

    for ch in s.chars() {
        match ch {
            '<' => {
                angle += 1;
                current.push(ch);
            }
            '>' => {
                angle = angle.saturating_sub(1);
                current.push(ch);
            }
            '(' => {
                paren += 1;
                current.push(ch);
            }
            ')' => {
                paren = paren.saturating_sub(1);
                current.push(ch);
            }
            '[' => {
                bracket += 1;
                current.push(ch);
            }
            ']' => {
                bracket = bracket.saturating_sub(1);
                current.push(ch);
            }
            ',' if angle == 0 && paren == 0 && bracket == 0 => {
                out.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

pub(super) fn to_snake_case(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        if ch.is_ascii_uppercase() {
            let prev_is_lower = idx > 0 && chars[idx - 1].is_ascii_lowercase();
            let next_is_lower = idx + 1 < chars.len() && chars[idx + 1].is_ascii_lowercase();
            if !out.is_empty() && !out.ends_with('_') && (prev_is_lower || next_is_lower) {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "item".to_string()
    } else if trimmed.as_bytes()[0].is_ascii_digit() {
        format!("n_{}", trimmed)
    } else {
        trimmed
    }
}

pub(super) fn to_pascal_case(input: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in input.chars() {
        if !ch.is_ascii_alphanumeric() {
            cap_next = true;
            continue;
        }
        if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "Item".to_string()
    } else if out.as_bytes()[0].is_ascii_digit() {
        format!("N{}", out)
    } else {
        out
    }
}

fn to_camel_case(input: &str) -> String {
    let pascal = to_pascal_case(input);
    let mut chars = pascal.chars();
    match chars.next() {
        Some(first) => {
            let mut res = String::new();
            res.push(first.to_ascii_lowercase());
            res.push_str(chars.as_str());
            res
        }
        None => "item".to_string(),
    }
}

pub(super) fn to_screaming_snake_case(input: &str) -> String {
    to_snake_case(input).to_ascii_uppercase()
}

pub(super) fn sanitize_python_ident(name: &str) -> String {
    let snake = to_snake_case(name);
    match snake.as_str() {
        "false" | "none" | "true" | "and" | "as" | "assert" | "async" | "await" | "break"
        | "class" | "continue" | "def" | "del" | "elif" | "else" | "except" | "finally" | "for"
        | "from" | "global" | "if" | "import" | "in" | "is" | "lambda" | "nonlocal" | "not"
        | "or" | "pass" | "raise" | "return" | "try" | "while" | "with" | "yield" | "match"
        | "case" | "type" => format!("{}_", snake),
        _ => snake,
    }
}

pub(super) fn sanitize_ts_ident(name: &str) -> String {
    let camel = to_camel_case(name);
    match camel.as_str() {
        "break" | "case" | "catch" | "class" | "const" | "continue" | "debugger" | "default"
        | "delete" | "do" | "else" | "enum" | "export" | "extends" | "false" | "finally"
        | "for" | "function" | "if" | "import" | "in" | "instanceof" | "new" | "null"
        | "return" | "super" | "switch" | "this" | "throw" | "true" | "try" | "typeof" | "var"
        | "void" | "while" | "with" | "yield" => format!("{}_", camel),
        _ => camel,
    }
}
