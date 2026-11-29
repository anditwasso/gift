// SPDX-License-Identifier: MPL-2.0
// @spec(MIGRATE-V24-001)
//! Lossless CST/token-stream source migrator (`giftc migrate`) for canonical Gift syntax.
//!
//! Transformations covered:
//! 1. `:` indentation blocks -> `{ ... }` (including `elif` -> `else if`)
//! 2. Statement-level mutating method calls `x.push(v)` -> `x <- x.push(v)` state transitions
//! 3. `?.` optional chaining (and `??`) -> explicit `match ... { Some(__vN) => ..., None => ... }`
//! 4. Map syntax normalization (`Dict`/`HashMap` -> `Map`, `#{ k: v }` / `{ "k": v }` -> `Map { "k" => v }`)

#![forbid(unsafe_code)]

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Maximum single file size (16 MiB) permitted during bounded reads to prevent OOM.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriviaKind {
    Whitespace,
    Newline,
    LineComment,
    BlockComment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trivia {
    pub kind: TriviaKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Ident,
    Number,
    StringLit,
    Punct, // :, ;, ,, ., ?., ??, <-, =>, #{, {, }, (, ), [, ], ->, =, etc.
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstToken {
    pub kind: TokenKind,
    pub text: String,
    pub leading_trivia: Vec<Trivia>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MigrationStats {
    pub indent_blocks_converted: usize,
    pub mut_calls_to_transitions: usize,
    pub optional_chains_lowered: usize,
    pub map_syntaxes_normalized: usize,
}

#[derive(Debug, Clone)]
pub struct FileMigrationResult {
    pub path: PathBuf,
    pub changed: bool,
    pub stats: MigrationStats,
    pub original: String,
    pub migrated: String,
    pub unified_diff: String,
}

#[derive(Debug, Clone, Copy)]
pub struct MigrateOptions {
    pub dry_run: bool,
}

/// Lexes source into a lossless token stream preserving full leading trivia.
pub fn tokenize_lossless(src: &str) -> Vec<CstToken> {
    let chars: Vec<char> = src.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;

    loop {
        let mut leading = Vec::new();
        while let Some(&c) = chars.get(i) {
            let next = chars.get(i + 1).copied();
            if c == '\r' && next == Some('\n') {
                leading.push(Trivia {
                    kind: TriviaKind::Newline,
                    text: "\n".to_string(),
                });
                i += 2;
            } else if c == '\n' {
                leading.push(Trivia {
                    kind: TriviaKind::Newline,
                    text: "\n".to_string(),
                });
                i += 1;
            } else if c == ' ' || c == '\t' {
                let start = i;
                while chars.get(i).is_some_and(|&ch| ch == ' ' || ch == '\t') {
                    i += 1;
                }
                leading.push(Trivia {
                    kind: TriviaKind::Whitespace,
                    text: chars.get(start..i).unwrap_or(&[]).iter().collect(),
                });
            } else if c == '/' && next == Some('/') {
                let start = i;
                while chars.get(i).is_some_and(|&ch| ch != '\n' && ch != '\r') {
                    i += 1;
                }
                leading.push(Trivia {
                    kind: TriviaKind::LineComment,
                    text: chars.get(start..i).unwrap_or(&[]).iter().collect(),
                });
            } else if c == '/' && next == Some('*') {
                let start = i;
                i += 2;
                while i + 1 < chars.len()
                    && !(chars.get(i) == Some(&'*') && chars.get(i + 1) == Some(&'/'))
                {
                    i += 1;
                }
                if i + 1 < chars.len() {
                    i += 2;
                }
                leading.push(Trivia {
                    kind: TriviaKind::BlockComment,
                    text: chars.get(start..i).unwrap_or(&[]).iter().collect(),
                });
            } else {
                break;
            }
        }

        let Some(&c) = chars.get(i) else {
            tokens.push(CstToken {
                kind: TokenKind::Eof,
                text: String::new(),
                leading_trivia: leading,
            });
            break;
        };

        let next = chars.get(i + 1).copied();

        if c == '"' {
            let start = i;
            i += 1;
            while let Some(&ch) = chars.get(i) {
                if ch == '\\' && i + 1 < chars.len() {
                    i += 2;
                } else if ch == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            tokens.push(CstToken {
                kind: TokenKind::StringLit,
                text: chars.get(start..i).unwrap_or(&[]).iter().collect(),
                leading_trivia: leading,
            });
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while chars
                .get(i)
                .is_some_and(|&ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                i += 1;
            }
            tokens.push(CstToken {
                kind: TokenKind::Ident,
                text: chars.get(start..i).unwrap_or(&[]).iter().collect(),
                leading_trivia: leading,
            });
        } else if c.is_ascii_digit() {
            let start = i;
            while let Some(&ch) = chars.get(i) {
                if !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.') {
                    break;
                }
                if ch == '.' && chars.get(i + 1).is_some_and(|n| !n.is_ascii_digit()) {
                    break;
                }
                i += 1;
            }
            tokens.push(CstToken {
                kind: TokenKind::Number,
                text: chars.get(start..i).unwrap_or(&[]).iter().collect(),
                leading_trivia: leading,
            });
        } else {
            let text = if let Some(two) = next.map(|n| format!("{c}{n}")).filter(|s| {
                matches!(
                    s.as_str(),
                    "?." | "??" | "<-" | "->" | "=>" | "#{" | "==" | "!=" | "<=" | ">=" | "::"
                )
            }) {
                i += 2;
                two
            } else {
                i += 1;
                c.to_string()
            };
            tokens.push(CstToken {
                kind: TokenKind::Punct,
                text,
                leading_trivia: leading,
            });
        }
    }

    tokens
}

pub fn render_tokens(tokens: &[CstToken]) -> String {
    let mut out = String::new();
    for tok in tokens {
        for tr in &tok.leading_trivia {
            out.push_str(&tr.text);
        }
        out.push_str(&tok.text);
    }
    out
}

/// Losslessly migrates a single legacy Gift source file to canonical surface syntax.
pub fn migrate_source_v23_to_v24(src: &str) -> (String, MigrationStats) {
    let normalized = src.replace("\r\n", "\n");
    let mut stats = MigrationStats::default();

    // Pass 1: Token/CST-level indentation blocks (`:` -> `{ ... }`, `elif` -> `else if`).
    let mut tokens = tokenize_lossless(&normalized);
    tokens = pass_indent_blocks_to_braces(tokens, &mut stats);

    // Pass 2: Map syntax normalization (`Dict`/`HashMap` -> `Map`, `#{ k: v }` / `{ "k": v }` -> `Map { k => v }`).
    tokens = pass_normalize_maps(tokens, &mut stats);

    // Pass 3: `?.` optional chaining (and `??`) -> explicit `match`.
    tokens = pass_lower_optional_chaining(tokens, &mut stats);

    // Pass 4: Statement-level mutating method calls -> `<-` state transitions.
    tokens = pass_mut_calls_to_transitions(tokens, &mut stats);

    (render_tokens(&tokens), stats)
}

fn validate_no_parent_traversal(path: &Path) -> io::Result<()> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "path traversal component `..` is forbidden: `{}`",
                path.display()
            ),
        ));
    }
    Ok(())
}

fn validate_safe_relative_path(rel: &Path) -> io::Result<()> {
    if rel.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("absolute relative path is forbidden: `{}`", rel.display()),
        ));
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(_) => {}
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "invalid relative path component is forbidden: `{}`",
                        rel.display()
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn reject_symlink_target(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "refusing to overwrite or follow symlink `{}`",
                path.display()
            ),
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn read_bounded_utf8_with_limit(path: &Path, max_bytes: u64) -> io::Result<String> {
    crate::read_file_to_string_bounded(path, max_bytes).map_err(|err| {
        let kind = if err.starts_with("E-IO-OPEN:") {
            io::ErrorKind::NotFound
        } else {
            io::ErrorKind::InvalidData
        };
        io::Error::new(kind, err)
    })
}

/// Migrates a file or directory recursively, supporting `--dry-run` unified diff preview.
pub fn migrate_path(path: &Path, opts: MigrateOptions) -> io::Result<Vec<FileMigrationResult>> {
    migrate_path_with_limit(path, opts, MAX_FILE_BYTES as u64)
}

/// Migrates a file or directory recursively with an explicit per-file read byte limit.
pub fn migrate_path_with_limit(
    path: &Path,
    opts: MigrateOptions,
    max_file_bytes: u64,
) -> io::Result<Vec<FileMigrationResult>> {
    validate_no_parent_traversal(path)?;
    let root_meta = fs::symlink_metadata(path)?;
    if root_meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing to migrate symlink `{}`", path.display()),
        ));
    }
    let mut files = Vec::new();
    if root_meta.is_file() {
        files.push(path.to_path_buf());
    } else if root_meta.is_dir() {
        collect_gift_files(path, &mut files)?;
    }
    files.sort();

    let mut results = Vec::new();
    for file in files {
        validate_no_parent_traversal(&file)?;
        if root_meta.is_dir() {
            let rel = file.strip_prefix(path).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "file `{}` escapes migration root `{}`",
                        file.display(),
                        path.display()
                    ),
                )
            })?;
            validate_safe_relative_path(rel)?;
        }
        reject_symlink_target(&file)?;
        let original = read_bounded_utf8_with_limit(&file, max_file_bytes)?.replace("\r\n", "\n");
        let (migrated, stats) = migrate_source_v23_to_v24(&original);
        let changed = migrated != original;
        let unified_diff = if changed {
            build_unified_diff(&file.display().to_string(), &original, &migrated)
        } else {
            String::new()
        };
        if changed && !opts.dry_run {
            reject_symlink_target(&file)?;
            let tmp = file.with_extension("gift.migrating");
            validate_no_parent_traversal(&tmp)?;
            reject_symlink_target(&tmp)?;
            fs::write(&tmp, migrated.as_bytes())?;
            fs::rename(&tmp, &file)?;
        }
        results.push(FileMigrationResult {
            path: file,
            changed,
            stats,
            original,
            migrated,
            unified_diff,
        });
    }
    Ok(results)
}

fn collect_gift_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if entry.file_name() != "target" && entry.file_name() != "archive" {
                collect_gift_files(&p, out)?;
            }
        } else if meta.is_file() && p.extension().and_then(|s| s.to_str()) == Some("gift") {
            out.push(p);
        }
    }
    Ok(())
}

// ============================================================================
// Pass 1: `:` indentation blocks -> `{ ... }`
// ============================================================================

fn is_block_header_keyword(word: &str) -> bool {
    matches!(
        word,
        "fn" | "if"
            | "else"
            | "elif"
            | "else if"
            | "match"
            | "for"
            | "while"
            | "design"
            | "state"
            | "transition"
            | "on_err"
            | "effect"
            | "handle"
    )
}

/// Groups the token stream into logical source lines while preserving each token's full trivia.
fn split_tokens_by_line(tokens: Vec<CstToken>) -> (Vec<Vec<CstToken>>, Vec<Trivia>) {
    let mut lines: Vec<Vec<CstToken>> = vec![Vec::new()];
    let mut eof_trivia = Vec::new();

    for tok in tokens {
        if tok.kind == TokenKind::Eof {
            eof_trivia = tok.leading_trivia;
            break;
        }
        let mut before_nl = Vec::new();
        let mut after_nl = Vec::new();
        let mut saw_nl = false;

        for tr in tok.leading_trivia {
            if tr.kind == TriviaKind::Newline {
                if saw_nl {
                    // Consecutive blank lines: finish the previous line and start a new blank line.
                    if let Some(last_line) = lines.last_mut() {
                        last_line.push(CstToken {
                            kind: TokenKind::Punct,
                            text: String::new(),
                            leading_trivia: std::mem::take(&mut after_nl),
                        });
                    }
                    lines.push(Vec::new());
                } else {
                    before_nl.push(tr);
                    saw_nl = true;
                }
            } else if saw_nl {
                after_nl.push(tr);
            } else {
                before_nl.push(tr);
            }
        }

        if saw_nl {
            if !before_nl.is_empty()
                && let Some(last_line) = lines.last_mut()
            {
                last_line.push(CstToken {
                    kind: TokenKind::Punct,
                    text: String::new(),
                    leading_trivia: before_nl,
                });
            }
            lines.push(vec![CstToken {
                kind: tok.kind,
                text: tok.text,
                leading_trivia: after_nl,
            }]);
        } else if let Some(last_line) = lines.last_mut() {
            last_line.push(CstToken {
                kind: tok.kind,
                text: tok.text,
                leading_trivia: before_nl,
            });
        }
    }

    (lines, eof_trivia)
}

fn line_indent_width(line: &[CstToken]) -> Option<usize> {
    let first_real = line.iter().find(|t| !t.text.is_empty())?;
    let mut width = 0usize;
    for tr in &first_real.leading_trivia {
        if tr.kind == TriviaKind::Whitespace {
            for ch in tr.text.chars() {
                width += if ch == '\t' { 2 } else { 1 };
            }
        }
    }
    Some(width)
}

fn pass_indent_blocks_to_braces(
    tokens: Vec<CstToken>,
    stats: &mut MigrationStats,
) -> Vec<CstToken> {
    let (mut lines, eof_trivia) = split_tokens_by_line(tokens);
    let mut out_lines: Vec<Vec<CstToken>> = Vec::with_capacity(lines.len() + 8);
    // Track base indentation widths (parent indent) for open indentation blocks.
    let mut open_indents: Vec<usize> = Vec::new();

    for mut line in lines.drain(..) {
        if let Some(indent) = line_indent_width(&line) {
            // Close open blocks with `}` whenever the current line indent is <= the top block header indent.
            while let Some(&parent_indent) = open_indents.last() {
                if indent <= parent_indent {
                    open_indents.pop();
                    out_lines.push(make_closing_brace_line(parent_indent));
                } else {
                    break;
                }
            }

            // `elif` -> `else if`
            if let Some(first) = line.iter_mut().find(|t| !t.text.is_empty())
                && first.kind == TokenKind::Ident
                && first.text == "elif"
            {
                first.text = "else if".to_string();
            }

            // Check whether this line is a `keyword ... :` block header.
            let first_word = line
                .iter()
                .find(|t| !t.text.is_empty())
                .map(|t| t.text.clone())
                .unwrap_or_default();
            let last_real_idx = line.iter().rposition(|t| !t.text.is_empty());

            if is_block_header_keyword(&first_word)
                && let Some(idx) = last_real_idx
                && let Some(last_tok) = line.get_mut(idx)
                && last_tok.kind == TokenKind::Punct
                && last_tok.text == ":"
            {
                last_tok.text = " {".to_string();
                open_indents.push(indent);
                stats.indent_blocks_converted += 1;
            }
        }

        out_lines.push(line);
    }

    // Close any remaining open blocks at end-of-file.
    while let Some(parent_indent) = open_indents.pop() {
        out_lines.push(make_closing_brace_line(parent_indent));
    }

    let mut rebuilt = String::new();
    for (idx, line) in out_lines.iter().enumerate() {
        for tok in line {
            for tr in &tok.leading_trivia {
                rebuilt.push_str(&tr.text);
            }
            rebuilt.push_str(&tok.text);
        }
        if idx + 1 < out_lines.len() && !rebuilt.ends_with('\n') {
            rebuilt.push('\n');
        }
    }
    for tr in eof_trivia {
        rebuilt.push_str(&tr.text);
    }
    tokenize_lossless(&rebuilt)
}

fn make_closing_brace_line(indent: usize) -> Vec<CstToken> {
    let mut trivia = Vec::new();
    if indent > 0 {
        trivia.push(Trivia {
            kind: TriviaKind::Whitespace,
            text: " ".repeat(indent),
        });
    }
    vec![CstToken {
        kind: TokenKind::Punct,
        text: "}".to_string(),
        leading_trivia: trivia,
    }]
}

// ============================================================================
// Pass 2: Map syntax normalization
// ============================================================================

fn pass_normalize_maps(tokens: Vec<CstToken>, stats: &mut MigrationStats) -> Vec<CstToken> {
    let mut out = Vec::with_capacity(tokens.len() + 8);
    let mut i = 0;

    while let Some(tok) = tokens.get(i) {
        // 1. Normalize type names: `Dict` / `HashMap` -> `Map`.
        if tok.kind == TokenKind::Ident && (tok.text == "Dict" || tok.text == "HashMap") {
            let mut cloned = tok.clone();
            cloned.text = "Map".to_string();
            out.push(cloned);
            stats.map_syntaxes_normalized += 1;
            i += 1;
            continue;
        }

        // 2. Normalize explicit `#{ k: v, ... }` -> `Map { k => v, ... }`.
        if tok.kind == TokenKind::Punct
            && tok.text == "#{"
            && let Some(close_idx) = find_matching_brace(&tokens, i)
            && let Some(slice) = tokens.get(i..=close_idx)
        {
            emit_normalized_map_literal(slice, &mut out);
            stats.map_syntaxes_normalized += 1;
            i = close_idx + 1;
            continue;
        }

        // 3. Normalize string-keyed maps `{ "k": v, ... }` -> `Map { "k" => v, ... }` (keeping `{ field: v }` as a record).
        if tok.kind == TokenKind::Punct
            && tok.text == "{"
            && tokens
                .get(i + 1)
                .is_some_and(|n| n.kind == TokenKind::StringLit)
            && tokens
                .get(i + 2)
                .is_some_and(|n| n.kind == TokenKind::Punct && n.text == ":")
            && let Some(close_idx) = find_matching_brace(&tokens, i)
            && let Some(slice) = tokens.get(i..=close_idx)
        {
            emit_normalized_map_literal(slice, &mut out);
            stats.map_syntaxes_normalized += 1;
            i = close_idx + 1;
            continue;
        }

        out.push(tok.clone());
        i += 1;
    }

    out
}

fn find_matching_brace(tokens: &[CstToken], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        if tok.kind == TokenKind::Punct && (tok.text == "{" || tok.text == "#{") {
            depth += 1;
        } else if tok.kind == TokenKind::Punct && tok.text == "}" {
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn emit_normalized_map_literal(slice: &[CstToken], out: &mut Vec<CstToken>) {
    let Some((first_tok, rest)) = slice.split_first() else {
        return;
    };
    let Some((last_tok, middle)) = rest.split_last() else {
        return;
    };
    let mut first = first_tok.clone();
    first.kind = TokenKind::Ident;
    first.text = "Map {".to_string();
    out.push(first);

    let mut nested = 0usize;
    for tok in middle {
        if tok.kind == TokenKind::Punct && (tok.text == "{" || tok.text == "(" || tok.text == "[") {
            nested += 1;
        } else if tok.kind == TokenKind::Punct
            && (tok.text == "}" || tok.text == ")" || tok.text == "]")
        {
            nested = nested.saturating_sub(1);
        }

        if nested == 0 && tok.kind == TokenKind::Punct && tok.text == ":" {
            let mut arrow = tok.clone();
            if arrow.leading_trivia.is_empty() {
                arrow.leading_trivia.push(Trivia {
                    kind: TriviaKind::Whitespace,
                    text: " ".to_string(),
                });
            }
            arrow.text = "=>".to_string();
            out.push(arrow);
        } else {
            out.push(tok.clone());
        }
    }
    out.push(last_tok.clone());
}

// ============================================================================
// Pass 3: `?.` optional chaining (+ `??`) -> explicit `match`
// ============================================================================

fn pass_lower_optional_chaining(
    tokens: Vec<CstToken>,
    stats: &mut MigrationStats,
) -> Vec<CstToken> {
    let mut out = Vec::with_capacity(tokens.len() + 16);
    let mut i = 0;
    let mut var_counter = 0usize;

    while let Some(cur_tok) = tokens.get(i) {
        // Detect `<ident> ?. <member>(args)? (?. ...)* (?? <fallback>)?`.
        if cur_tok.kind == TokenKind::Ident
            && tokens
                .get(i + 1)
                .is_some_and(|t| t.kind == TokenKind::Punct && t.text == "?.")
        {
            let leading = cur_tok.leading_trivia.clone();
            let base = cur_tok.text.clone();
            let mut cursor = i + 1;
            let mut segments: Vec<String> = Vec::new();

            while tokens
                .get(cursor)
                .is_some_and(|t| t.kind == TokenKind::Punct && t.text == "?.")
            {
                cursor += 1;
                let Some(seg_tok) = tokens.get(cursor) else {
                    break;
                };
                let mut seg = seg_tok.text.clone();
                cursor += 1;
                // Consume trailing call arguments `(...)` if present.
                if tokens
                    .get(cursor)
                    .is_some_and(|t| t.kind == TokenKind::Punct && t.text == "(")
                {
                    let mut depth = 0usize;
                    while let Some(t) = tokens.get(cursor) {
                        for tr in &t.leading_trivia {
                            seg.push_str(&tr.text);
                        }
                        seg.push_str(&t.text);
                        if t.kind == TokenKind::Punct && t.text == "(" {
                            depth += 1;
                        } else if t.kind == TokenKind::Punct && t.text == ")" {
                            depth -= 1;
                            cursor += 1;
                            if depth == 0 {
                                break;
                            }
                            continue;
                        }
                        cursor += 1;
                    }
                }
                segments.push(seg);
            }

            // Check for an immediately following `?? <fallback_atom>`.
            let fallback = if tokens
                .get(cursor)
                .is_some_and(|t| t.kind == TokenKind::Punct && t.text == "??")
                && let Some(fb_tok) = tokens.get(cursor + 1)
            {
                let fb = fb_tok.text.clone();
                cursor += 2;
                Some(fb)
            } else {
                None
            };

            let lowered =
                build_nested_match(&base, &segments, fallback.as_deref(), &mut var_counter);
            out.push(CstToken {
                kind: TokenKind::Ident,
                text: lowered,
                leading_trivia: leading,
            });
            stats.optional_chains_lowered += 1;
            i = cursor;
            continue;
        }

        out.push(cur_tok.clone());
        i += 1;
    }

    out
}

fn build_nested_match(
    base: &str,
    segments: &[String],
    fallback: Option<&str>,
    counter: &mut usize,
) -> String {
    let none_branch = fallback.unwrap_or("None");
    let Some((first_seg, rest_segs)) = segments.split_first() else {
        return base.to_string();
    };
    let var = format!("__v{}", *counter);
    *counter += 1;
    let access = format!("{var}.{first_seg}");
    if rest_segs.is_empty() {
        format!("match {base} {{ Some({var}) => {access}, None => {none_branch} }}")
    } else {
        let inner = build_nested_match(&access, rest_segs, fallback, counter);
        format!("match {base} {{ Some({var}) => {inner}, None => {none_branch} }}")
    }
}

// ============================================================================
// Pass 4: Mutating method calls -> `<-` state transitions
// ============================================================================

fn is_mutating_method(name: &str) -> bool {
    matches!(
        name,
        "push"
            | "pop"
            | "insert"
            | "remove"
            | "debit"
            | "credit"
            | "set"
            | "update"
            | "clear"
            | "append"
            | "extend"
            | "commit"
            | "reset"
    ) || name.starts_with("set_")
        || name.starts_with("add_")
        || name.starts_with("remove_")
}

fn pass_mut_calls_to_transitions(
    tokens: Vec<CstToken>,
    stats: &mut MigrationStats,
) -> Vec<CstToken> {
    let mut out = Vec::with_capacity(tokens.len() + 16);
    let mut i = 0;

    while let Some(cur_tok) = tokens.get(i) {
        let is_stmt_start = i == 0
            || cur_tok
                .leading_trivia
                .iter()
                .any(|tr| tr.kind == TriviaKind::Newline)
            || matches!(
                tokens.get(i.saturating_sub(1)).map(|t| t.text.as_str()),
                Some("{") | Some(";")
            );

        // Match statement-leading `target.mut_method(...)` (excluding `target <- ...` and `let ...`).
        if is_stmt_start
            && cur_tok.kind == TokenKind::Ident
            && tokens
                .get(i + 1)
                .is_some_and(|t| t.kind == TokenKind::Punct && t.text == ".")
            && tokens
                .get(i + 2)
                .is_some_and(|t| t.kind == TokenKind::Ident && is_mutating_method(&t.text))
            && tokens
                .get(i + 3)
                .is_some_and(|t| t.kind == TokenKind::Punct && t.text == "(")
        {
            let target = cur_tok.text.clone();
            let leading = cur_tok.leading_trivia.clone();

            // Emit `target <- `.
            out.push(CstToken {
                kind: TokenKind::Ident,
                text: target.clone(),
                leading_trivia: leading,
            });
            out.push(CstToken {
                kind: TokenKind::Punct,
                text: "<-".to_string(),
                leading_trivia: vec![Trivia {
                    kind: TriviaKind::Whitespace,
                    text: " ".to_string(),
                }],
            });
            // Replace the original receiver's leading trivia with a single space.
            out.push(CstToken {
                kind: TokenKind::Ident,
                text: target,
                leading_trivia: vec![Trivia {
                    kind: TriviaKind::Whitespace,
                    text: " ".to_string(),
                }],
            });
            stats.mut_calls_to_transitions += 1;
            i += 1;
            continue;
        }

        out.push(cur_tok.clone());
        i += 1;
    }

    out
}

// ============================================================================
// Pure-Rust deterministic unified diff generator (used by `--dry-run`)
// ============================================================================

pub fn build_unified_diff(path: &str, old: &str, new: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let m = a.len();
    let n = b.len();

    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    let dp_at = |grid: &[Vec<usize>], r: usize, c: usize| -> usize {
        grid.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0)
    };
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            let val = if a.get(i) == b.get(j) {
                dp_at(&dp, i + 1, j + 1) + 1
            } else {
                dp_at(&dp, i + 1, j).max(dp_at(&dp, i, j + 1))
            };
            if let Some(cell) = dp.get_mut(i).and_then(|row| row.get_mut(j)) {
                *cell = val;
            }
        }
    }

    let mut ops: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while let (Some(&ai), Some(&bj)) = (a.get(i), b.get(j)) {
        if ai == bj {
            ops.push((' ', ai));
            i += 1;
            j += 1;
        } else if dp_at(&dp, i + 1, j) >= dp_at(&dp, i, j + 1) {
            ops.push(('-', ai));
            i += 1;
        } else {
            ops.push(('+', bj));
            j += 1;
        }
    }
    while let Some(&ai) = a.get(i) {
        ops.push(('-', ai));
        i += 1;
    }
    while let Some(&bj) = b.get(j) {
        ops.push(('+', bj));
        j += 1;
    }

    let mut out = format!("--- a/{path}\n+++ b/{path}\n@@ -1,{m} +1,{n} @@\n");
    for (tag, line) in ops {
        out.push(tag);
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_all_four_v23_constructs_and_preserves_comments() {
        let v23 = r#"// Preserve top-level comment: must not rewrite a?.b ledger.push(1)
fn transfer(ledger: Dict<Str, Int>, user: Option<User>):
  let cfg = { "mode": "strict", "retry": 3 }
  let rec = { amount: 100 }
  let city = user?.profile?.city ?? "SG"
  if cfg.is_valid():
    ledger.debit(100)
  elif rec.amount > 0:
    ledger.credit(50)
"#;

        let (v24, stats) = migrate_source_v23_to_v24(v23);
        assert!(
            v24.contains("// Preserve top-level comment: must not rewrite a?.b ledger.push(1)")
        );
        assert!(v24.contains("fn transfer(ledger: Map<Str, Int>, user: Option<User>) {"));
        assert!(v24.contains("Map { \"mode\" => \"strict\", \"retry\" => 3 }"));
        // Record literal remains unchanged.
        assert!(v24.contains("{ amount: 100 }"));
        // Optional chaining expansion.
        assert!(v24.contains("match user { Some(__v0) => match __v0.profile { Some(__v1) => __v1.city, None => \"SG\" }, None => \"SG\" }"));
        // State transition rewrite.
        assert!(v24.contains("ledger <- ledger.debit(100)"));
        assert!(v24.contains("ledger <- ledger.credit(50)"));
        assert!(v24.contains("else if rec.amount > 0 {"));

        assert_eq!(stats.indent_blocks_converted, 3);
        assert_eq!(stats.mut_calls_to_transitions, 2);
        assert_eq!(stats.optional_chains_lowered, 1);
        assert_eq!(stats.map_syntaxes_normalized, 2);

        // Idempotency check: re-running migration on already-migrated canonical source produces zero diff.
        let (v24_again, stats_again) = migrate_source_v23_to_v24(&v24);
        assert_eq!(v24, v24_again);
        assert_eq!(stats_again, MigrationStats::default());
    }

    #[test]
    fn dry_run_produces_unified_diff() {
        let diff = build_unified_diff(
            "demo.gift",
            "ledger.push(1)\n",
            "ledger <- ledger.push(1)\n",
        );
        assert!(diff.contains("--- a/demo.gift"));
        assert!(diff.contains("-ledger.push(1)"));
        assert!(diff.contains("+ledger <- ledger.push(1)"));
    }
}
