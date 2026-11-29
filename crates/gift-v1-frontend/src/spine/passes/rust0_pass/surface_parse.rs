//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! P-1 surface-source parser and type-expression lowerer for Rust-0 codegen.

use super::super::validate_ident;
use super::layout::{is_static_string_literal, parse_const_usize_arg};
use super::*;

pub(super) fn strip_p1_line_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i: usize = 0;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = source[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len()
                    && let Some(ch) = source[i..].chars().next()
                {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            if let Some(ch) = source[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }

        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

pub(super) fn parse_p1_module(cleaned: &str) -> Result<P1Module, Vec<String>> {
    let mut cursor = P1Cursor::new(cleaned);
    let mut module = P1Module::default();
    let mut errors = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }

        let Some(kw) = cursor.read_ident() else {
            let line = cursor.read_line().trim();
            if !line.is_empty() {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-TOKEN: unexpected top-level line `{line}`"
                ));
            }
            continue;
        };

        match kw {
            "bind" | "module" | "import" | "export" => {
                let _ = cursor.read_line();
            }
            "type" => match parse_p1_type_decl(&mut cursor) {
                Ok(decl) => module.types.push(decl),
                Err(err) => errors.push(err),
            },
            "unit" => match parse_p1_unit_decls(&mut cursor) {
                Ok(mut decls) => module.units.append(&mut decls),
                Err(err) => errors.push(err),
            },
            "port" => match parse_p1_port_decl(&mut cursor) {
                Ok(decl) => module.ports.push(decl),
                Err(err) => errors.push(err),
            },
            "fn" => match parse_p1_fn_decl(&mut cursor, true) {
                Ok(decl) => module.fns.push(decl),
                Err(err) => errors.push(err),
            },
            other => {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-DECL: unsupported top-level declaration `{other}`"
                ));
                let _ = cursor.read_line();
            }
        }
    }

    if errors.is_empty() {
        Ok(module)
    } else {
        Err(errors)
    }
}

fn parse_p1_generics(cursor: &mut P1Cursor<'_>) -> Result<Vec<String>, String> {
    cursor.skip_inline_ws();
    if cursor.peek_byte() != Some(b'<') {
        return Ok(Vec::new());
    }
    let raw = cursor.read_balanced(b'<', b'>')?;
    let mut params = Vec::new();
    for part in split_top_level(raw, b',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_ident(trimmed, "generic parameter")?;
        params.push(trimmed.to_owned());
    }
    Ok(params)
}

fn parse_p1_type_decl(cursor: &mut P1Cursor<'_>) -> Result<P1TypeDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected type name after `type`".to_owned())?;
    validate_ident(name, "type")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'=') => {
            cursor.pos += 1;
            if cursor.peek_next_non_ws_byte() == Some(b'|') {
                let variants = parse_p1_enum_variants(cursor)?;
                Ok(P1TypeDecl {
                    name: name.to_owned(),
                    generics,
                    kind: P1TypeKind::Enum { variants },
                })
            } else {
                let rest = cursor.read_line().trim();
                if rest.contains('|') {
                    let variants = parse_p1_inline_variants(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Enum { variants },
                    })
                } else {
                    let target = lower_p1_type_str(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Alias { target },
                    })
                }
            }
        }
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        _ => {
            let _ = cursor.read_line();
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Marker,
            })
        }
    }
}

fn parse_p1_enum_variants(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    while cursor.peek_next_non_ws_byte() == Some(b'|') {
        cursor.skip_ws();
        cursor.consume_byte(b'|');
        cursor.skip_inline_ws();
        let vname = cursor
            .read_ident()
            .ok_or_else(|| "expected enum variant name after `|`".to_owned())?;
        validate_ident(vname, "enum variant")?;
        cursor.skip_inline_ws();
        let (fields, tuple_tys) = if cursor.peek_byte() == Some(b'(') {
            let payload = cursor.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_inline_variants(raw: &str) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    for segment in split_top_level(raw, b'|') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut c = P1Cursor::new(trimmed);
        let vname = c
            .read_ident()
            .ok_or_else(|| format!("expected enum variant name in `{trimmed}`"))?;
        validate_ident(vname, "enum variant")?;
        c.skip_inline_ws();
        let (fields, tuple_tys) = if c.peek_byte() == Some(b'(') {
            let payload = c.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_variant_payload(raw: &str) -> Result<(Vec<P1Field>, Vec<String>), String> {
    let parts = split_top_level(raw, b',');
    let mut fields = Vec::new();
    let mut tuple_tys = Vec::new();
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(colon_idx) = find_top_level_byte(trimmed, b':') {
            let fname = trimmed[..colon_idx].trim();
            let fty = trimmed[colon_idx + 1..].trim();
            validate_ident(fname, "variant field")?;
            fields.push(P1Field {
                name: fname.to_owned(),
                ty: lower_p1_type_str(fty)?,
                is_decimal: fty.trim() == "Decimal",
            });
        } else {
            tuple_tys.push(lower_p1_type_str(trimmed)?);
        }
    }
    Ok((fields, tuple_tys))
}

fn parse_p1_unit_decls(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1UnitDecl>, String> {
    cursor.skip_inline_ws();
    let first_name = cursor
        .read_ident()
        .ok_or_else(|| "expected unit name after `unit`".to_owned())?;
    validate_ident(first_name, "unit")?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b',') => {
            let mut units = vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }];
            while cursor.consume_byte(b',') {
                cursor.skip_inline_ws();
                let next_name = cursor
                    .read_ident()
                    .ok_or_else(|| "expected unit name after `,`".to_owned())?;
                validate_ident(next_name, "unit")?;
                units.push(P1UnitDecl {
                    name: next_name.to_owned(),
                    fields: Vec::new(),
                    contracts: P1Contracts::default(),
                    methods: Vec::new(),
                    is_marker: true,
                });
                cursor.skip_inline_ws();
            }
            let _ = cursor.read_line();
            Ok(units)
        }
        _ => {
            let _ = cursor.read_line();
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }])
        }
    }
}

fn parse_p1_port_decl(cursor: &mut P1Cursor<'_>) -> Result<P1PortDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected port name after `port`".to_owned())?;
    validate_ident(name, "port")?;
    cursor.skip_ws();
    let body_src = cursor.read_balanced(b'{', b'}')?;
    let mut inner = P1Cursor::new(body_src);
    let mut methods = Vec::new();
    while !inner.is_eof() {
        inner.skip_ws();
        if inner.is_eof() {
            break;
        }
        if inner.read_ident() == Some("fn") {
            methods.push(parse_p1_fn_decl(&mut inner, false)?);
        } else {
            let _ = inner.read_line();
        }
    }
    Ok(P1PortDecl {
        name: name.to_owned(),
        methods,
    })
}

fn parse_p1_member_block(
    block_src: &str,
) -> Result<(Vec<P1Field>, P1Contracts, Vec<P1FnDecl>), String> {
    let mut cursor = P1Cursor::new(block_src);
    let mut fields = Vec::new();
    let mut contracts = P1Contracts::default();
    let mut methods = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }
        let Some(ident) = cursor.read_ident() else {
            let _ = cursor.read_line();
            continue;
        };

        match ident {
            "always" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.always.push(expr.to_owned());
                }
            }
            "keep" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.keep.push(expr.to_owned());
                }
            }
            "never" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.never.push(expr.to_owned());
                }
            }
            "fn" => {
                methods.push(parse_p1_fn_decl(&mut cursor, true)?);
            }
            field_name => {
                cursor.skip_inline_ws();
                if cursor.consume_byte(b':') {
                    let rest = cursor.read_line().trim().trim_end_matches(',');
                    let (ty_part, default_part) = match find_top_level_byte(rest, b'=') {
                        Some(eq_idx) => (rest[..eq_idx].trim(), Some(rest[eq_idx + 1..].trim())),
                        None => (rest, None),
                    };
                    validate_ident(field_name, "field")?;
                    let mut lowered_ty = lower_p1_type_str(ty_part)?;
                    if lowered_ty == "String" && default_part.is_some_and(is_static_string_literal)
                    {
                        lowered_ty = "&'static str".to_owned();
                    }
                    fields.push(P1Field {
                        name: field_name.to_owned(),
                        ty: lowered_ty,
                        is_decimal: ty_part.trim() == "Decimal",
                    });
                } else {
                    let _ = cursor.read_line();
                }
            }
        }
    }

    Ok((fields, contracts, methods))
}

fn parse_p1_fn_decl(cursor: &mut P1Cursor<'_>, expect_body: bool) -> Result<P1FnDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected function name after `fn`".to_owned())?;
    validate_ident(name, "function")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();
    let params_src = cursor.read_balanced(b'(', b')')?;
    let params = parse_p1_field_list(params_src)?;

    let header = if expect_body {
        read_fn_header_until_brace(cursor)?
    } else {
        cursor.read_line().trim().to_owned()
    };

    let (ret_ty, effects, within_budget) = parse_p1_fn_header(&header)?;

    let body_raw = if expect_body {
        cursor.read_balanced(b'{', b'}')?.trim().to_owned()
    } else {
        String::new()
    };

    Ok(P1FnDecl {
        name: name.to_owned(),
        generics,
        params,
        ret_ty,
        effects,
        within_budget,
        body_raw,
    })
}

fn read_fn_header_until_brace(cursor: &mut P1Cursor<'_>) -> Result<String, String> {
    let bytes = cursor.src.as_bytes();
    let start = cursor.pos;
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;

    while cursor.pos < bytes.len() {
        match bytes[cursor.pos] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' if angle_depth == 0 && paren_depth == 0 => {
                return Ok(cursor.src[start..cursor.pos].trim().to_owned());
            }
            _ => {}
        }
        cursor.pos += 1;
    }

    Err(format!(
        "expected `{{` to start function body after `{}`",
        cursor.src[start..cursor.pos].trim()
    ))
}

fn parse_p1_fn_header(header: &str) -> Result<(String, Vec<String>, Option<String>), String> {
    let (before_within, within_budget) = split_keyword_clause(header, "within");
    let (before_eff, effects) = if let Some(bang_idx) = find_top_level_byte(before_within, b'!') {
        let eff_raw = before_within[bang_idx + 1..].trim();
        let mut effs = Vec::new();
        for part in split_top_level(eff_raw, b',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                validate_ident(trimmed, "port effect")?;
                effs.push(trimmed.to_owned());
            }
        }
        (before_within[..bang_idx].trim(), effs)
    } else {
        (before_within.trim(), Vec::new())
    };

    let ret_ty = if let Some(arrow_idx) = find_top_level_arrow(before_eff) {
        let ty_raw = before_eff[arrow_idx + 2..].trim();
        lower_p1_type_str(ty_raw)?
    } else {
        "()".to_owned()
    };

    Ok((ret_ty, effects, within_budget))
}

fn split_keyword_clause<'a>(text: &'a str, kw: &str) -> (&'a str, Option<String>) {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut i: usize = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            _ if angle_depth == 0
                && paren_depth == 0
                && bytes[i..].starts_with(kw_bytes)
                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')
                && bytes
                    .get(i + kw_bytes.len())
                    .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_') =>
            {
                let rest = text[i + kw_bytes.len()..].trim();
                let clause = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_owned())
                };
                return (text[..i].trim(), clause);
            }
            _ => {}
        }
        i += 1;
    }

    (text.trim(), None)
}

fn parse_p1_field_list(raw: &str) -> Result<Vec<P1Field>, String> {
    let mut fields = Vec::new();
    for item in split_top_level(raw, b',') {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let colon_idx = find_top_level_byte(trimmed, b':')
            .ok_or_else(|| format!("expected `name: Type` in `{trimmed}`"))?;
        let fname = trimmed[..colon_idx].trim();
        let rest = trimmed[colon_idx + 1..].trim();
        let (fty, default_part) = match find_top_level_byte(rest, b'=') {
            Some(eq_idx) => (rest[..eq_idx].trim(), Some(rest[eq_idx + 1..].trim())),
            None => (rest, None),
        };
        validate_ident(fname, "field or parameter")?;
        let mut lowered_ty = lower_p1_type_str(fty)?;
        if lowered_ty == "String" && default_part.is_some_and(is_static_string_literal) {
            lowered_ty = "&'static str".to_owned();
        }
        fields.push(P1Field {
            name: fname.to_owned(),
            ty: lowered_ty,
            is_decimal: fty.trim() == "Decimal",
        });
    }
    Ok(fields)
}

pub(super) fn lower_p1_type_str(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "()" || trimmed == "Unit" {
        return Ok("()".to_owned());
    }
    if matches!(
        trimmed,
        "&'static str" | "StaticText" | "ConstText" | "StaticStr" | "LiteralText"
    ) {
        return Ok("&'static str".to_owned());
    }
    if matches!(
        trimmed,
        "ScaledI64" | "NarrowDecimal" | "SmallDecimal" | "Decimal64"
    ) {
        return Ok("ScaledI64".to_owned());
    }

    if let Some(lt_idx) = trimmed.find('<')
        && trimmed.ends_with('>')
    {
        let base = trimmed[..lt_idx].trim();
        let inner = &trimmed[lt_idx + 1..trimmed.len() - 1];
        let mut lowered_args = Vec::new();
        for arg in split_top_level(inner, b',') {
            let a = arg.trim();
            if a.is_empty() {
                continue;
            }
            if a == "static" || a == "'static" {
                lowered_args.push("static".to_owned());
            } else if parse_const_usize_arg(a).is_some() {
                lowered_args.push(a.to_owned());
            } else {
                lowered_args.push(lower_p1_type_str(a)?);
            }
        }
        return match base {
            "Text" | "Str" | "String" | "BoundedStr" if lowered_args.len() == 1 => {
                if lowered_args[0] == "static" {
                    Ok("&'static str".to_owned())
                } else if let Some(cap) = parse_const_usize_arg(&lowered_args[0]) {
                    if (1..=BOUNDED_STR_MAX_INLINE_BYTES).contains(&cap) {
                        Ok(format!("BoundedStr<{cap}>"))
                    } else {
                        Ok("String".to_owned())
                    }
                } else {
                    Ok("String".to_owned())
                }
            }
            "Decimal" if !lowered_args.is_empty() && lowered_args.len() <= 2 => {
                if let Some(scale) = parse_const_usize_arg(&lowered_args[0])
                    && scale <= NARROW_DECIMAL_MAX_SCALE
                {
                    return Ok("ScaledI64".to_owned());
                }
                Ok("i128".to_owned())
            }
            "Outcome" | "Result" if lowered_args.len() == 2 => Ok(format!(
                "Result<{}, {}>",
                lowered_args[0],
                wrap_gift_failure_ty(&lowered_args[1])
            )),
            "Option" | "Maybe" if lowered_args.len() == 1 => {
                Ok(format!("Option<{}>", lowered_args[0]))
            }
            "Box" if lowered_args.len() == 1 => Ok(format!("Box<{}>", lowered_args[0])),
            "List" | "Vec" | "Seq" if lowered_args.len() == 1 => {
                Ok(format!("Vec<{}>", lowered_args[0]))
            }
            "Map" | "BTreeMap" | "BoundedMap" | "SmallLinearMap" | "DetIndexMap"
                if lowered_args.len() == 3 =>
            {
                if let Some(cap) = parse_const_usize_arg(&lowered_args[2])
                    && (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap)
                {
                    return Ok(format!(
                        "SmallLinearMap<{}, {}, {cap}>",
                        lowered_args[0], lowered_args[1]
                    ));
                }
                Ok(format!(
                    "std::collections::BTreeMap<{}, {}>",
                    lowered_args[0], lowered_args[1]
                ))
            }
            "Map" | "BTreeMap" | "HashMap" if lowered_args.len() == 2 => Ok(format!(
                "std::collections::BTreeMap<{}, {}>",
                lowered_args[0], lowered_args[1]
            )),
            "Set" | "BTreeSet" | "BoundedSet" if lowered_args.len() == 2 => {
                if let Some(cap) = parse_const_usize_arg(&lowered_args[1])
                    && (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap)
                {
                    return Ok(format!("SmallLinearMap<{}, (), {cap}>", lowered_args[0]));
                }
                Ok(format!("std::collections::BTreeSet<{}>", lowered_args[0]))
            }
            "Set" | "BTreeSet" | "HashSet" if lowered_args.len() == 1 => {
                Ok(format!("std::collections::BTreeSet<{}>", lowered_args[0]))
            }
            other => {
                validate_ident(other, "generic type")?;
                Ok(format!("{other}<{}>", lowered_args.join(", ")))
            }
        };
    }

    match trimmed {
        "Int" | "Decimal" | "Duration" => Ok("i128".to_owned()),
        "UInt" | "Nat" => Ok("u128".to_owned()),
        "Bool" => Ok("bool".to_owned()),
        "Str" | "Text" | "String" => Ok("String".to_owned()),
        "Float" => Ok("f64".to_owned()),
        other => {
            validate_ident(other, "type")?;
            Ok(other.to_owned())
        }
    }
}

pub(super) fn split_top_level(input: &str, delim: u8) -> Vec<&str> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == delim && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&input[start..]);
    parts
}

fn find_top_level_byte(input: &str, target: u8) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == target && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_top_level_arrow(input: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut i: usize = 0;

    while i + 1 < bytes.len() {
        match bytes[i] {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'-' if bytes[i + 1] == b'>' && paren_depth == 0 && angle_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}
