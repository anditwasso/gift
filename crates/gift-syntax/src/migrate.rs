#![forbid(unsafe_code)]

//! Deterministic `gift migrate-v1` source migrator from legacy v0 Gift syntax to Clean Spec v1.0.
//!
//! Rewrites legacy v0 constructs while preserving string literals (`"..."`) and `//` line comments:
//! - `;` statement terminators -> removed (or newline-split when separating same-line statements)
//! - `/* ... */` block comments -> `//` line comments
//! - `usize` type identifier -> `u64` (configurable to `Int` via [`MigrateOptions`])
//! - `?.` optional chaining -> explicit `match` expression
//! - `@attr` annotations -> Clean Spec v1.0 `by ...`, `#N`, or `// gift-lint: allow(...)`
//!
//! Every rewrite is recorded in [`MigrationResult::edits`] as a [`MigrationEdit`] audit entry,
//! and repeated application of [`migrate_v0_to_v1`] is strictly idempotent.

/// Category of a single v0 -> v1 migration rewrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MigrationKind {
    /// Removed or newline-split a legacy `;` statement terminator.
    RemoveSemicolon,
    /// Converted a `/* ... */` block comment into `//` line comment(s).
    BlockCommentToLine,
    /// Rewrote legacy `usize` type identifier to `u64` or `Int`.
    RewriteUsizeType,
    /// Rewrote `?.` optional chaining into an explicit `match` expression.
    RewriteOptionalChain,
    /// Rewrote a legacy `@attr` annotation into Clean Spec v1.0 syntax.
    RewriteAtAnnotation,
}

/// Target type when migrating legacy `usize` identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsizeTarget {
    /// Fixed-width unsigned 64-bit integer (`u64`).
    U64,
    /// Gift canonical integer (`Int`).
    Int,
}

impl UsizeTarget {
    /// Canonical type name written during migration.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            UsizeTarget::U64 => "u64",
            UsizeTarget::Int => "Int",
        }
    }
}

/// Options controlling `gift migrate-v1` behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrateOptions {
    /// Replacement type for legacy `usize` identifiers.
    pub usize_target: UsizeTarget,
}

impl Default for MigrateOptions {
    fn default() -> Self {
        Self {
            usize_target: UsizeTarget::U64,
        }
    }
}

/// Audit record describing a single deterministic source rewrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationEdit {
    /// Kind of migration rewrite performed.
    pub kind: MigrationKind,
    /// 1-based line number in the input source where the edit starts.
    pub line: usize,
    /// 1-based column number (byte/ASCII offset) in the input source where the edit starts.
    pub column: usize,
    /// Start byte offset in the input source.
    pub byte_start: usize,
    /// Exclusive end byte offset in the input source.
    pub byte_end: usize,
    /// Exact original slice replaced.
    pub original: String,
    /// Replacement text written to the migrated output.
    pub replacement: String,
    /// Short audit explanation of the rewrite.
    pub reason: String,
}

/// Result of running [`migrate_v0_to_v1`] or [`migrate_v0_to_v1_with_options`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationResult {
    /// Migrated Clean Spec v1.0 source text.
    pub output: String,
    /// Ordered audit log of every rewrite applied.
    pub edits: Vec<MigrationEdit>,
    /// `true` if `output != src` (equivalently `!edits.is_empty()`).
    pub changed: bool,
}

/// Deterministically migrates legacy Gift v0 source text to Clean Spec v1.0 using default options
/// (`usize` -> `u64`).
#[must_use]
pub fn migrate_v0_to_v1(src: &str) -> MigrationResult {
    migrate_v0_to_v1_with_options(src, &MigrateOptions::default())
}

/// Deterministically migrates legacy Gift v0 source text to Clean Spec v1.0 with custom options.
#[must_use]
pub fn migrate_v0_to_v1_with_options(src: &str, options: &MigrateOptions) -> MigrationResult {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut edits = Vec::new();

    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;

    while i < bytes.len() {
        // 1. Preserve string literals verbatim (handling escapes like `\"` and `\\`).
        if bytes[i] == b'"' {
            let start = i;
            out.push('"');
            i += 1;
            col += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    let ch1 = src[i..].chars().next().unwrap_or('\\');
                    out.push(ch1);
                    i += ch1.len_utf8();
                    col += 1;
                    if i < bytes.len() {
                        let ch2 = src[i..].chars().next().unwrap_or(' ');
                        out.push(ch2);
                        if ch2 == '\n' {
                            line += 1;
                            col = 1;
                        } else {
                            col += 1;
                        }
                        i += ch2.len_utf8();
                    }
                    continue;
                }
                let ch = src[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
                if ch == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                if ch == '"' && i > start + 1 {
                    break;
                }
            }
            continue;
        }

        // 2. Preserve existing `//` line comments verbatim to end of line.
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                let ch = src[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
                col += 1;
            }
            continue;
        }

        // 3. Convert `/* ... */` block comments to `//` line comments.
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let start = i;
            let start_line = line;
            let start_col = col;
            let indent = current_line_indent(src, start);

            let close_pos = find_block_comment_end(bytes, i + 2);
            let end = match close_pos {
                Some(pos) => pos + 2,
                None => bytes.len(),
            };
            let inner_end = match close_pos {
                Some(pos) => pos,
                None => bytes.len(),
            };

            let original = &src[start..end];
            let inner = &src[start + 2..inner_end];
            let has_trailing_code = has_non_ws_before_newline(src, end);
            let replacement = convert_block_comment(inner, &indent, has_trailing_code);

            out.push_str(&replacement);
            edits.push(MigrationEdit {
                kind: MigrationKind::BlockCommentToLine,
                line: start_line,
                column: start_col,
                byte_start: start,
                byte_end: end,
                original: original.to_string(),
                replacement,
                reason: "Converted legacy `/* ... */` block comment to `//` line comment(s)".to_string(),
            });

            advance_line_col(original, &mut line, &mut col);
            i = end;
            continue;
        }

        // 4. Rewrite `@attr` annotations to Clean Spec v1.0 syntax.
        if bytes[i] == b'@' {
            let start = i;
            let start_line = line;
            let start_col = col;
            let end = scan_at_annotation_end(src, start);
            let original = &src[start..end];
            let replacement = rewrite_at_annotation(original);

            out.push_str(&replacement);
            edits.push(MigrationEdit {
                kind: MigrationKind::RewriteAtAnnotation,
                line: start_line,
                column: start_col,
                byte_start: start,
                byte_end: end,
                original: original.to_string(),
                replacement,
                reason: "Rewrote legacy `@` annotation to Clean Spec v1.0 syntax".to_string(),
            });

            advance_line_col(original, &mut line, &mut col);
            i = end;
            continue;
        }

        // 5. Remove or newline-split `;` statement terminators.
        if bytes[i] == b';' {
            let start = i;
            let start_line = line;
            let start_col = col;
            let mut end = i + 1;

            // Check whether another statement follows on the same physical line.
            let next_non_space = skip_horizontal_ws(bytes, end);
            let replacement = if next_non_space < bytes.len()
                && bytes[next_non_space] != b'\n'
                && bytes[next_non_space] != b'\r'
                && bytes[next_non_space] != b'}'
                && !(bytes[next_non_space] == b'/'
                    && next_non_space + 1 < bytes.len()
                    && bytes[next_non_space + 1] == b'/')
            {
                end = next_non_space;
                let indent = current_line_indent(src, start);
                format!("\n{indent}")
            } else {
                String::new()
            };

            let original = &src[start..end];
            out.push_str(&replacement);
            edits.push(MigrationEdit {
                kind: MigrationKind::RemoveSemicolon,
                line: start_line,
                column: start_col,
                byte_start: start,
                byte_end: end,
                original: original.to_string(),
                replacement,
                reason: "Removed legacy `;` statement terminator for newline ASI".to_string(),
            });

            advance_line_col(original, &mut line, &mut col);
            i = end;
            continue;
        }

        // 6. Rewrite whole-word `usize` -> `u64` / `Int`.
        if bytes[i] == b'u'
            && src[i..].starts_with("usize")
            && is_ident_boundary(bytes, i, i + 5)
        {
            let start = i;
            let end = i + 5;
            let replacement = options.usize_target.as_str().to_string();
            out.push_str(&replacement);
            edits.push(MigrationEdit {
                kind: MigrationKind::RewriteUsizeType,
                line,
                column: col,
                byte_start: start,
                byte_end: end,
                original: "usize".to_string(),
                replacement,
                reason: format!(
                    "Rewrote legacy `usize` to `{}`",
                    options.usize_target.as_str()
                ),
            });
            i = end;
            col += 5;
            continue;
        }

        // 7. Rewrite `recv?.member` optional chaining -> explicit `match` expression.
        if let Some((expr_end, recv, member)) = try_match_optional_chain(src, i) {
            let start = i;
            let start_line = line;
            let start_col = col;
            let original = &src[start..expr_end];
            let indent = current_line_indent(src, start);
            let replacement = format!(
                "match {recv} {{\n{indent}  Some(v) -> Some(v.{member})\n{indent}  None -> None\n{indent}}}"
            );

            out.push_str(&replacement);
            edits.push(MigrationEdit {
                kind: MigrationKind::RewriteOptionalChain,
                line: start_line,
                column: start_col,
                byte_start: start,
                byte_end: expr_end,
                original: original.to_string(),
                replacement,
                reason: "Rewrote legacy `?.` optional chain to explicit `match` expression"
                    .to_string(),
            });

            advance_line_col(original, &mut line, &mut col);
            i = expr_end;
            continue;
        }

        // Default: copy character unchanged.
        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }

    let changed = !edits.is_empty();
    MigrationResult {
        output: out,
        edits,
        changed,
    }
}

fn find_block_comment_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while i + 1 < bytes.len() {
        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn convert_block_comment(inner: &str, indent: &str, has_trailing_code: bool) -> String {
    let raw_lines: Vec<&str> = inner.lines().collect();
    if raw_lines.len() <= 1 {
        let body = inner.trim();
        let mut s = if body.is_empty() {
            "//".to_string()
        } else {
            format!("// {body}")
        };
        if has_trailing_code {
            s.push('\n');
            s.push_str(indent);
        }
        return s;
    }

    let mut rendered = Vec::new();
    for (idx, raw) in raw_lines.iter().enumerate() {
        let trimmed = raw.trim();
        let cleaned = trimmed
            .strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix('*'))
            .map(str::trim_start)
            .unwrap_or(trimmed);
        if (idx == 0 || idx + 1 == raw_lines.len()) && cleaned.is_empty() {
            continue;
        }
        if cleaned.is_empty() {
            rendered.push("//".to_string());
        } else {
            rendered.push(format!("// {cleaned}"));
        }
    }

    if rendered.is_empty() {
        rendered.push("//".to_string());
    }

    let mut out = rendered.join(&format!("\n{indent}"));
    if has_trailing_code {
        out.push('\n');
        out.push_str(indent);
    }
    out
}

fn scan_at_annotation_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'(' {
        let mut depth = 0usize;
        let mut in_str = false;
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
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    i
}

fn rewrite_at_annotation(attr: &str) -> String {
    let body = attr.strip_prefix('@').unwrap_or(attr);
    if let Some(args) = body
        .strip_prefix("derive(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return format!("by {}", args.trim());
    }
    if let Some(args) = body
        .strip_prefix("allow(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let args_trimmed = args.trim();
        if args_trimmed.contains("reason") {
            return format!("// gift-lint: allow({args_trimmed})");
        }
        return format!(
            "// gift-lint: allow({args_trimmed}, reason = \"migrated from v0 allow\")"
        );
    }
    if let Some(args) = body
        .strip_prefix("wire(")
        .or_else(|| body.strip_prefix("tag("))
        .and_then(|s| s.strip_suffix(')'))
    {
        return format!("#{}", args.trim());
    }
    if body == "test" {
        return "// gift-migrate: declare `port Test` in *_test.gift".to_string();
    }
    format!("// gift-migrate: removed legacy attr `{body}`")
}

/// Attempts to match a `<ident>(.<ident>)*?.<member>[(args)]` expression starting at `start`.
fn try_match_optional_chain(src: &str, start: usize) -> Option<(usize, &str, &str)> {
    let bytes = src.as_bytes();
    if start >= bytes.len() || !(bytes[start].is_ascii_alphabetic() || bytes[start] == b'_') {
        return None;
    }
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        return None;
    }

    // Scan receiver identifier path (`foo` or `foo.bar`).
    let mut i = start;
    loop {
        if i >= bytes.len() || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            return None;
        }
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        break;
    }

    let recv_end = i;
    if i + 1 >= bytes.len() || bytes[i] != b'?' || bytes[i + 1] != b'.' {
        return None;
    }
    i += 2; // consume `?.`

    let member_start = i;
    if i >= bytes.len() || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
        return None;
    }
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }

    // Optional call arguments `(...)` on the member.
    if i < bytes.len() && bytes[i] == b'(' {
        let mut depth = 0usize;
        let mut in_str = false;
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
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    Some((i, &src[start..recv_end], &src[member_start..i]))
}

fn current_line_indent(src: &str, pos: usize) -> String {
    let line_start = src[..pos].rfind('\n').map(|p| p + 1).unwrap_or(0);
    src[line_start..pos]
        .chars()
        .take_while(|&c| c == ' ' || c == '\t')
        .collect()
}

fn has_non_ws_before_newline(src: &str, pos: usize) -> bool {
    for b in &src.as_bytes()[pos..] {
        match *b {
            b'\n' | b'\r' => return false,
            b' ' | b'\t' => continue,
            _ => return true,
        }
    }
    false
}

fn skip_horizontal_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    i
}

fn is_ident_boundary(bytes: &[u8], start: usize, end: usize) -> bool {
    let before_ok = start == 0
        || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
    let after_ok = end >= bytes.len()
        || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
    before_ok && after_ok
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
        let legacy = r#"/* Header comment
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
"#;

        let res = migrate_v0_to_v1(legacy);
        assert!(res.changed);

        // Verify all 5 migration kinds are recorded.
        let kinds: Vec<MigrationKind> = res.edits.iter().map(|e| e.kind).collect();
        assert!(kinds.contains(&MigrationKind::BlockCommentToLine));
        assert!(kinds.contains(&MigrationKind::RewriteAtAnnotation));
        assert!(kinds.contains(&MigrationKind::RewriteUsizeType));
        assert!(kinds.contains(&MigrationKind::RemoveSemicolon));
        assert!(kinds.contains(&MigrationKind::RewriteOptionalChain));

        // Verify rewritten output content.
        assert!(res.output.contains("// Header comment"));
        assert!(res.output.contains("// describing legacy module"));
        assert!(res.output.contains("by Eq, Hash"));
        assert!(res
            .output
            .contains("// gift-lint: allow(shadowing, reason = \"migrated from v0 allow\")"));
        assert!(res.output.contains("#1 count: u64"));
        assert!(res.output.contains("bind n: u64 = 10"));
        assert!(res.output.contains("match user {"));
        assert!(res.output.contains("Some(v) -> Some(v.profile_name())"));
        assert!(!res.output.contains(';'));
        assert!(!res.output.contains("/*"));
        assert!(!res.output.contains("?."));
        assert!(!res.output.contains('@'));
        assert!(!res.output.contains("usize"));

        // Strict idempotence check: second pass produces zero edits and identical output.
        let second = migrate_v0_to_v1(&res.output);
        assert!(!second.changed);
        assert!(second.edits.is_empty());
        assert_eq!(second.output, res.output);
    }

    #[test]
    fn preserves_strings_and_line_comments_verbatim() {
        let src = r#"// Keep legacy mentions in line comments: @derive(Eq); /* ok */ usize a?.b
fn demo() -> String {
  bind msg = "keep @attr; /* block */ usize a?.b literally"
  msg
}
"#;
        let res = migrate_v0_to_v1(src);
        assert!(!res.changed);
        assert!(res.edits.is_empty());
        assert_eq!(res.output, src);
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

        // Verify idempotence with custom options as well.
        let second = migrate_v0_to_v1_with_options(&res.output, &opts);
        assert!(!second.changed);
        assert!(second.edits.is_empty());
        assert_eq!(second.output, res.output);
    }

    #[test]
    fn audit_edit_spans_match_original_source_slices() {
        let src = "bind x: usize = 1;\n";
        let res = migrate_v0_to_v1(src);
        assert_eq!(res.edits.len(), 2);
        for edit in &res.edits {
            assert_eq!(&src[edit.byte_start..edit.byte_end], edit.original);
            assert_eq!(edit.line, 1);
        }
        assert_eq!(res.edits[0].kind, MigrationKind::RewriteUsizeType);
        assert_eq!(res.edits[0].column, 9);
        assert_eq!(res.edits[1].kind, MigrationKind::RemoveSemicolon);
        assert_eq!(res.edits[1].column, 18);
    }
}
