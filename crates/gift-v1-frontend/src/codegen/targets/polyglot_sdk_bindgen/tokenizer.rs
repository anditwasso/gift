//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

// ============================================================================
// Gift v1.0 Tokenizer
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TokenKind {
    Ident(String),
    Number(String),
    StringLit(String),
    Arrow,      // ->
    FatArrow,   // =>
    ColonColon, // ::
    PipeGt,     // |>
    LBrace,     // {
    RBrace,     // }
    LParen,     // (
    RParen,     // )
    LBracket,   // [
    RBracket,   // ]
    LAngle,     // <
    RAngle,     // >
    Colon,      // :
    Semi,       // ;
    Comma,      // ,
    Dot,        // .
    Eq,         // =
    Pipe,       // |
    Other(String),
}

pub(super) fn tokenize(src: &str) -> Vec<TokenKind> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut out = Vec::new();

    while i < len {
        let b = bytes[i];

        // Skip whitespace
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Line comment: // ...
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Block comment: /* ... */
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }

        // String literal
        if b == b'"' {
            i += 1;
            let mut lit = String::new();
            while i < len {
                let ch = bytes[i];
                if ch == b'\\' && i + 1 < len {
                    lit.push(bytes[i + 1] as char);
                    i += 2;
                } else if ch == b'"' {
                    i += 1;
                    break;
                } else {
                    lit.push(ch as char);
                    i += 1;
                }
            }
            out.push(TokenKind::StringLit(lit));
            continue;
        }

        // Char literal
        if b == b'\'' {
            i += 1;
            let mut lit = String::new();
            while i < len {
                let ch = bytes[i];
                if ch == b'\\' && i + 1 < len {
                    lit.push(bytes[i + 1] as char);
                    i += 2;
                } else if ch == b'\'' {
                    i += 1;
                    break;
                } else {
                    lit.push(ch as char);
                    i += 1;
                }
            }
            out.push(TokenKind::StringLit(lit));
            continue;
        }

        // Identifier
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(TokenKind::Ident(src[start..i].to_string()));
            continue;
        }

        // Number literal (including decimals and duration/unit suffixes)
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || (bytes[i] == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit()))
            {
                i += 1;
            }
            out.push(TokenKind::Number(src[start..i].to_string()));
            continue;
        }

        // Two-character tokens
        if i + 1 < len {
            let pair = &src[i..i + 2];
            match pair {
                "->" => {
                    out.push(TokenKind::Arrow);
                    i += 2;
                    continue;
                }
                "=>" => {
                    out.push(TokenKind::FatArrow);
                    i += 2;
                    continue;
                }
                "::" => {
                    out.push(TokenKind::ColonColon);
                    i += 2;
                    continue;
                }
                "|>" => {
                    out.push(TokenKind::PipeGt);
                    i += 2;
                    continue;
                }
                "==" | "!=" | "<=" | ">=" | "&&" | "||" | "+?" | "-?" | "*?" | "/?" | ".." => {
                    out.push(TokenKind::Other(pair.to_string()));
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single-character tokens
        let single = match b {
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b'<' => TokenKind::LAngle,
            b'>' => TokenKind::RAngle,
            b':' => TokenKind::Colon,
            b';' => TokenKind::Semi,
            b',' => TokenKind::Comma,
            b'.' => TokenKind::Dot,
            b'=' => TokenKind::Eq,
            b'|' => TokenKind::Pipe,
            _ => {
                // Advance safely across UTF-8 char boundary
                let ch = src[i..].chars().next().unwrap_or('?');
                let ch_len = ch.len_utf8();
                i += ch_len;
                out.push(TokenKind::Other(ch.to_string()));
                continue;
            }
        };
        out.push(single);
        i += 1;
    }

    out
}

pub(super) fn token_to_text(tok: &TokenKind) -> String {
    match tok {
        TokenKind::Ident(s) | TokenKind::Number(s) | TokenKind::Other(s) => s.clone(),
        TokenKind::StringLit(s) => format!("\"{}\"", s),
        TokenKind::Arrow => "->".to_string(),
        TokenKind::FatArrow => "=>".to_string(),
        TokenKind::ColonColon => "::".to_string(),
        TokenKind::PipeGt => "|>".to_string(),
        TokenKind::LBrace => "{".to_string(),
        TokenKind::RBrace => "}".to_string(),
        TokenKind::LParen => "(".to_string(),
        TokenKind::RParen => ")".to_string(),
        TokenKind::LBracket => "[".to_string(),
        TokenKind::RBracket => "]".to_string(),
        TokenKind::LAngle => "<".to_string(),
        TokenKind::RAngle => ">".to_string(),
        TokenKind::Colon => ":".to_string(),
        TokenKind::Semi => ";".to_string(),
        TokenKind::Comma => ",".to_string(),
        TokenKind::Dot => ".".to_string(),
        TokenKind::Eq => "=".to_string(),
        TokenKind::Pipe => "|".to_string(),
    }
}

