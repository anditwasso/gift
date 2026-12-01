#![forbid(unsafe_code)]

//! Deterministic `gift migrate-v1` source migrator from legacy v0 Gift syntax to Clean Spec v1.0.
//!
//! Rewrites legacy `;`, `/* ... */`, `usize`, `?.`, and `@attr` while preserving string literals
//! and `//` line comments verbatim. Every rewrite is recorded in [`MigrationResult::edits`], and
//! repeated application of [`migrate_v0_to_v1`] is strictly idempotent.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MigrationKind {
    RemoveSemicolon,
    BlockCommentToLine,
    RewriteUsizeType,
    RewriteOptionalChain,
    RewriteAtAnnotation,
    RewriteUnsafeKeyword,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsizeTarget {
    U64,
    Int,
}

impl UsizeTarget {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::U64 => "U64",
            Self::Int => "Int",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrateOptions {
    pub usize_target: UsizeTarget,
}

impl Default for MigrateOptions {
    fn default() -> Self {
        Self {
            usize_target: UsizeTarget::U64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationEdit {
    pub kind: MigrationKind,
    pub line: usize,
    pub column: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub original: String,
    pub replacement: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationResult {
    pub output: String,
    pub edits: Vec<MigrationEdit>,
    pub changed: bool,
}

#[must_use]
pub fn migrate_v0_to_v1(src: &str) -> MigrationResult {
    migrate_v0_to_v1_with_options(src, &MigrateOptions::default())
}

type RewriteOut = (MigrationKind, usize, String, String);
type RewriteRule = fn(&str, usize, &MigrateOptions) -> Option<RewriteOut>;

const REWRITE_RULES: &[RewriteRule] = &[
    rule_block_comment,
    rule_at_annotation,
    rule_semicolon,
    rule_usize,
    rule_unsafe,
    rule_optional_chain,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeBodyState {
    Idle,
    Header,
    AfterEq,
    InBraces(usize),
}

/// Deterministically migrates legacy Gift v0 source text to Clean Spec v1.0 with custom options.
#[must_use]
pub fn migrate_v0_to_v1_with_options(src: &str, options: &MigrateOptions) -> MigrationResult {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut edits = Vec::new();
    let mut pending_derives: Vec<String> = Vec::new();
    let mut type_state = TypeBodyState::Idle;
    let (mut i, mut line, mut col) = (0usize, 1usize, 1usize);

    while i < bytes.len() {
        if bytes[i] == b'"' || src[i..].starts_with("//") {
            let end = if bytes[i] == b'"' {
                scan_string_end(src, i)
            } else {
                src[i..].find('\n').map_or(bytes.len(), |off| i + off)
            };
            let slice = &src[i..end];
            out.push_str(slice);
            advance_line_col(slice, &mut line, &mut col);
            i = end;
            continue;
        }

        // Capture legacy `@derive(...)` so it can be emitted as trailing `by ...` after the type body.
        if src[i..].starts_with("@derive(") {
            let attr_end = scan_balanced_parens(bytes, i + 7);
            let args = src[i + 8..attr_end.saturating_sub(1)].trim();
            let original = &src[i..attr_end];
            let replacement = format!("by {args}");
            edits.push(MigrationEdit {
                kind: MigrationKind::RewriteAtAnnotation,
                line,
                column: col,
                byte_start: i,
                byte_end: attr_end,
                original: original.to_string(),
                replacement,
                reason: "Moved legacy `@derive(...)` annotation to trailing `by ...` clause after type body".to_string(),
            });
            if !args.is_empty() {
                pending_derives.push(args.to_string());
            }
            let mut next = skip_horizontal_ws(bytes, attr_end);
            if next < bytes.len()
                && bytes[next] == b'\r'
                && next + 1 < bytes.len()
                && bytes[next + 1] == b'\n'
            {
                next += 2;
            } else if next < bytes.len() && bytes[next] == b'\n' {
                next += 1;
            }
            advance_line_col(&src[i..next], &mut line, &mut col);
            i = next;
            continue;
        }

        if let Some((kind, end, replacement, reason)) =
            REWRITE_RULES.iter().find_map(|rule| rule(src, i, options))
        {
            let original = &src[i..end];
            out.push_str(&replacement);
            edits.push(MigrationEdit {
                kind,
                line,
                column: col,
                byte_start: i,
                byte_end: end,
                original: original.to_string(),
                replacement,
                reason,
            });
            advance_line_col(original, &mut line, &mut col);
            i = end;
            continue;
        }

        if !pending_derives.is_empty()
            && type_state == TypeBodyState::Idle
            && ((src[i..].starts_with("type") && is_ident_boundary(bytes, i, i + 4))
                || (src[i..].starts_with("unit") && is_ident_boundary(bytes, i, i + 4)))
        {
            type_state = TypeBodyState::Header;
        }

        let ch = src[i..].chars().next().unwrap_or(' ');
        match (type_state, ch) {
            (TypeBodyState::Header, '=') => {
                type_state = TypeBodyState::AfterEq;
                out.push(ch);
            }
            (TypeBodyState::Header | TypeBodyState::AfterEq, '{') => {
                type_state = TypeBodyState::InBraces(1);
                out.push(ch);
            }
            (TypeBodyState::InBraces(depth), '{') => {
                type_state = TypeBodyState::InBraces(depth + 1);
                out.push(ch);
            }
            (TypeBodyState::InBraces(1), '}') => {
                out.push(ch);
                out.push_str(" by ");
                out.push_str(&pending_derives.join(", "));
                pending_derives.clear();
                type_state = TypeBodyState::Idle;
            }
            (TypeBodyState::InBraces(depth), '}') => {
                type_state = TypeBodyState::InBraces(depth - 1);
                out.push(ch);
            }
            (TypeBodyState::AfterEq, '\n') => {
                out.push_str(" by ");
                out.push_str(&pending_derives.join(", "));
                pending_derives.clear();
                type_state = TypeBodyState::Idle;
                out.push(ch);
            }
            _ => out.push(ch),
        }
        i += ch.len_utf8();
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }

    if !pending_derives.is_empty() {
        if !out.is_empty() && !out.ends_with([' ', '\n']) {
            out.push(' ');
        }
        out.push_str("by ");
        out.push_str(&pending_derives.join(", "));
    }

    let changed = !edits.is_empty();
    MigrationResult {
        output: out,
        edits,
        changed,
    }
}

fn rule_block_comment(src: &str, start: usize, _: &MigrateOptions) -> Option<RewriteOut> {
    if !src[start..].starts_with("/*") {
        return None;
    }
    let close = src[start + 2..].find("*/").map(|off| start + 2 + off);
    let end = close.map_or(src.len(), |p| p + 2);
    let replacement = convert_block_comment(
        &src[start + 2..close.unwrap_or(src.len())],
        &current_line_indent(src, start),
        has_non_ws_before_newline(src, end),
    );
    Some((
        MigrationKind::BlockCommentToLine,
        end,
        replacement,
        "Converted legacy `/* ... */` block comment to `//` line comment(s)".to_string(),
    ))
}

fn rule_at_annotation(src: &str, start: usize, _: &MigrateOptions) -> Option<RewriteOut> {
    let bytes = src.as_bytes();
    if bytes[start] != b'@' {
        return None;
    }
    let mut end = start + 1;
    while end < bytes.len() && is_ident_cont(bytes[end]) {
        end += 1;
    }
    if end < bytes.len() && bytes[end] == b'(' {
        end = scan_balanced_parens(bytes, end);
    }
    Some((
        MigrationKind::RewriteAtAnnotation,
        end,
        rewrite_at_annotation(&src[start..end]),
        "Rewrote legacy `@` annotation to Clean Spec v1.0 syntax".to_string(),
    ))
}

fn rule_semicolon(src: &str, start: usize, _: &MigrateOptions) -> Option<RewriteOut> {
    let bytes = src.as_bytes();
    if bytes[start] != b';' {
        return None;
    }
    let mut end = start + 1;
    let next = skip_horizontal_ws(bytes, end);
    let replacement = if next < bytes.len()
        && !matches!(bytes[next], b'\n' | b'\r' | b'}')
        && !src[next..].starts_with("//")
    {
        end = next;
        format!("\n{}", current_line_indent(src, start))
    } else {
        String::new()
    };
    Some((
        MigrationKind::RemoveSemicolon,
        end,
        replacement,
        "Removed legacy `;` statement terminator for newline ASI".to_string(),
    ))
}

fn rule_usize(src: &str, start: usize, options: &MigrateOptions) -> Option<RewriteOut> {
    if !src[start..].starts_with("usize") || !is_ident_boundary(src.as_bytes(), start, start + 5) {
        return None;
    }
    let target = options.usize_target.as_str();
    Some((
        MigrationKind::RewriteUsizeType,
        start + 5,
        target.to_string(),
        format!("Rewrote legacy `usize` to `{target}`"),
    ))
}

fn rule_unsafe(src: &str, start: usize, _: &MigrateOptions) -> Option<RewriteOut> {
    if !src[start..].starts_with("unsafe") || !is_ident_boundary(src.as_bytes(), start, start + 6) {
        return None;
    }
    let end = skip_horizontal_ws(src.as_bytes(), start + 6);
    let indent = current_line_indent(src, start);
    let replacement = format!(
        "// gift-migrate [E-SYN-NO-UNSAFE]: removed forbidden `unsafe` keyword; use Zone C `port` boundary\n{indent}"
    );
    Some((
        MigrationKind::RewriteUnsafeKeyword,
        end,
        replacement,
        "E-SYN-NO-UNSAFE: `unsafe` keyword is prohibited in Gift Core v1.0; use a Zone C `port` boundary".to_string(),
    ))
}

fn rule_optional_chain(src: &str, start: usize, _: &MigrateOptions) -> Option<RewriteOut> {
    let (end, recv, member) = try_match_optional_chain(src, start)?;
    let indent = current_line_indent(src, start);
    let replacement = format!(
        "match {recv} {{\n{indent}  Some(v) -> Some(v.{member})\n{indent}  None -> None\n{indent}}}"
    );
    Some((
        MigrationKind::RewriteOptionalChain,
        end,
        replacement,
        "Rewrote legacy `?.` optional chain to explicit `match` expression".to_string(),
    ))
}

fn convert_block_comment(inner: &str, indent: &str, has_trailing_code: bool) -> String {
    let raw_lines: Vec<&str> = inner.lines().collect();
    let mut out = if raw_lines.len() <= 1 {
        let body = inner.trim();
        if body.is_empty() {
            "//".to_string()
        } else {
            format!("// {body}")
        }
    } else {
        let mut rendered = Vec::new();
        for (idx, raw) in raw_lines.iter().enumerate() {
            let trimmed = raw.trim();
            let cleaned = trimmed
                .strip_prefix("* ")
                .or_else(|| trimmed.strip_prefix('*'))
                .map_or(trimmed, str::trim_start);
            if (idx == 0 || idx + 1 == raw_lines.len()) && cleaned.is_empty() {
                continue;
            }
            rendered.push(if cleaned.is_empty() {
                "//".to_string()
            } else {
                format!("// {cleaned}")
            });
        }
        if rendered.is_empty() {
            rendered.push("//".to_string());
        }
        rendered.join(&format!("\n{indent}"))
    };
    if has_trailing_code {
        out.push('\n');
        out.push_str(indent);
    }
    out
}

const AT_PREFIX_REWRITES: &[(&str, &str)] = &[("derive(", "by "), ("wire(", "#"), ("tag(", "#")];

fn rewrite_at_annotation(attr: &str) -> String {
    let body = attr.strip_prefix('@').unwrap_or(attr);
    for &(prefix, replacement_prefix) in AT_PREFIX_REWRITES {
        if let Some(args) = body.strip_prefix(prefix).and_then(|s| s.strip_suffix(')')) {
            return format!("{replacement_prefix}{}", args.trim());
        }
    }
    if let Some(args) = body
        .strip_prefix("allow(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let trimmed = args.trim();
        return if trimmed.contains("reason") {
            format!("// gift-lint: allow({trimmed})")
        } else {
            format!("// gift-lint: allow({trimmed}, reason = \"migrated from v0 allow\")")
        };
    }
    if body == "test" {
        return "// gift-migrate: declare `port Test` in *_test.gift".to_string();
    }
    format!("// gift-migrate: removed legacy attr `{body}`")
}

fn try_match_optional_chain(src: &str, start: usize) -> Option<(usize, &str, &str)> {
    let bytes = src.as_bytes();
    if start >= bytes.len()
        || !is_ident_start(bytes[start])
        || (start > 0 && is_ident_cont(bytes[start - 1]))
    {
        return None;
    }
    let mut i = start;
    loop {
        if i >= bytes.len() || !is_ident_start(bytes[i]) {
            return None;
        }
        while i < bytes.len() && is_ident_cont(bytes[i]) {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        break;
    }
    let recv_end = i;
    if !src[i..].starts_with("?.") {
        return None;
    }
    i += 2;
    let member_start = i;
    if i >= bytes.len() || !is_ident_start(bytes[i]) {
        return None;
    }
    while i < bytes.len() && is_ident_cont(bytes[i]) {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'(' {
        i = scan_balanced_parens(bytes, i);
    }
    Some((i, &src[start..recv_end], &src[member_start..i]))
}

fn scan_string_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1 + src[i + 1..].chars().next().map_or(0, char::len_utf8);
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or(' ');
        i += ch.len_utf8();
        if ch == '"' {
            break;
        }
    }
    i
}

fn scan_balanced_parens(bytes: &[u8], mut i: usize) -> usize {
    let (mut depth, mut in_str) = (0usize, false);
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    i
}

const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}
const fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn current_line_indent(src: &str, pos: usize) -> String {
    let line_start = src[..pos].rfind('\n').map_or(0, |p| p + 1);
    src[line_start..pos]
        .chars()
        .take_while(|&c| matches!(c, ' ' | '\t'))
        .collect()
}

fn has_non_ws_before_newline(src: &str, pos: usize) -> bool {
    src.as_bytes()[pos..]
        .iter()
        .find(|&&b| !matches!(b, b' ' | b'\t'))
        .is_some_and(|&b| !matches!(b, b'\n' | b'\r'))
}

fn skip_horizontal_ws(bytes: &[u8], i: usize) -> usize {
    i + bytes[i..]
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count()
}

const fn is_ident_boundary(bytes: &[u8], start: usize, end: usize) -> bool {
    (start == 0 || !is_ident_cont(bytes[start - 1]))
        && (end >= bytes.len() || !is_ident_cont(bytes[end]))
}

fn advance_line_col(text: &str, line: &mut usize, col: &mut usize) {
    for ch in text.chars() {
        if ch == '\n' {
            *line += 1;
            *col = 1;
        } else {
            *col += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_all_legacy_v0_constructs_and_records_audit_log() {
        let legacy = "\
/* Header comment
 * describing legacy module
 */
@derive(Eq, Hash)
@allow(shadowing)
type Packet {
  @wire(1) count: usize;
}

fn inspect(user: User?) -> String? {
  bind n: usize = 10;
  bind name = user?.profile_name();
  name;
}
";
        let res = migrate_v0_to_v1(legacy);
        assert!(res.changed);
        let kinds: Vec<MigrationKind> = res.edits.iter().map(|e| e.kind).collect();
        for kind in [
            MigrationKind::BlockCommentToLine,
            MigrationKind::RewriteAtAnnotation,
            MigrationKind::RewriteUsizeType,
            MigrationKind::RemoveSemicolon,
            MigrationKind::RewriteOptionalChain,
        ] {
            assert!(kinds.contains(&kind));
        }
        for expected in [
            "// Header comment",
            "// describing legacy module",
            "} by Eq, Hash",
            "// gift-lint: allow(shadowing, reason = \"migrated from v0 allow\")",
            "#1 count: U64",
            "bind n: U64 = 10",
            "match user {",
            "Some(v) -> Some(v.profile_name())",
        ] {
            assert!(res.output.contains(expected));
        }
        for forbidden in [";", "/*", "?.", "@", "usize"] {
            assert!(!res.output.contains(forbidden));
        }

        let second = migrate_v0_to_v1(&res.output);
        assert!(!second.changed && second.edits.is_empty() && second.output == res.output);
    }

    #[test]
    fn preserves_strings_and_line_comments_verbatim() {
        let src = "\
// Keep legacy mentions in line comments: @derive(Eq); /* ok */ usize a?.b
fn demo() -> String {
  bind msg = \"keep @attr; /* block */ usize a?.b literally\"
  msg
}
";
        let res = migrate_v0_to_v1(src);
        assert!(!res.changed && res.edits.is_empty() && res.output == src);
    }

    #[test]
    fn supports_int_target_for_usize_and_same_line_semicolon_split() {
        let src = "fn f(n: usize) -> usize {\n  bind a = n; bind b = a\n  b\n}\n";
        let opts = MigrateOptions {
            usize_target: UsizeTarget::Int,
        };
        let res = migrate_v0_to_v1_with_options(src, &opts);
        assert!(res.changed);
        assert!(res.output.contains("fn f(n: Int) -> Int"));
        assert!(res.output.contains("  bind a = n\n  bind b = a\n"));

        let second = migrate_v0_to_v1_with_options(&res.output, &opts);
        assert!(!second.changed && second.edits.is_empty() && second.output == res.output);
    }

    #[test]
    fn audit_edit_spans_match_original_source_slices() {
        let src = "bind x: usize = 1;\n";
        let res = migrate_v0_to_v1(src);
        assert_eq!(res.edits.len(), 2);
        for edit in &res.edits {
            assert_eq!(
                (&src[edit.byte_start..edit.byte_end], edit.line),
                (edit.original.as_str(), 1)
            );
        }
        assert_eq!(
            (res.edits[0].kind, res.edits[0].column),
            (MigrationKind::RewriteUsizeType, 9)
        );
        assert_eq!(
            (res.edits[1].kind, res.edits[1].column),
            (MigrationKind::RemoveSemicolon, 18)
        );
    }

    #[test]
    fn migrates_derive_to_trailing_by_and_flags_unsafe() {
        let src = concat!(
            "@derive(Eq, Hash)\n",
            "type Status = {\n",
            "  | #1 Ok\n",
            "  | #2 Err(usize)\n",
            "}\n",
            "unsafe fn raw(n: usize) -> usize { n }\n",
        );
        let res = migrate_v0_to_v1(src);
        assert!(res.changed);
        assert!(res.output.contains("} by Eq, Hash"), "got: {}", res.output);
        assert!(res.output.contains("Err(U64)"), "got: {}", res.output);
        assert!(
            res.output.contains("fn raw(n: U64) -> U64"),
            "got: {}",
            res.output
        );
        assert!(
            res.output.contains("E-SYN-NO-UNSAFE"),
            "got: {}",
            res.output
        );
        assert!(
            res.edits
                .iter()
                .any(|e| e.kind == MigrationKind::RewriteUnsafeKeyword)
        );
        let second = migrate_v0_to_v1(&res.output);
        assert!(!second.changed && second.edits.is_empty() && second.output == res.output);
    }
}
