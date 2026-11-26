#![forbid(unsafe_code)]
// @spec(SPEC-M1)
// @spec(ADR-072) P-1 22 词零重载词法规范编译安全对齐（16 全局 + 4 上下文 + 2 循环域，SSOT: docs/spec/ref/tokens.json）
// @spec(ADR-073) 词典序约束多目标帕累托与边缘边界锁定（零歧义、零重载关键字集）

//! **DEPRECATED / 遗留前端退役公告（ADR-072 / ADR-073）**：
//! 本模块属于遗留前端实现，已被基于 **P-1 22 关键字零重载规范** 的规范前端
//! `frontend::p1_canonical`（及 `v27_unified_*` 管线）替代；保留全部既有 `pub`
//! 符号仅用于源码级向后兼容与平滑迁移。新代码请统一迁移至 `frontend::p1_canonical`。
//!
//! Gift 统一词法与物理层分析器（Unified Lexer · M1 单元 1–4）。
//!
//! 职责与不变量：
//! - `#![forbid(unsafe_code)]`，零外部 crate 依赖（仅 `std` + `serde`）；
//! - 复用 [`crate::omega_lexer`] 冻结的 12 个全局关键字表、Bidi 字符检测与遗留噪音迁移提示；
//! - **单元 1**：严格 UTF-8、零 BOM/NUL/裸 CR、UAX #15 NFC 检测、Stream-Safe 连续组合标记上限
//!   `K <= 30`（`E-SYN-STREAM-SAFE-OVERFLOW`）、全部 12 种 Bidi 控制字符拦截（`CVE-2021-42574`）；
//! - **单元 2**：12 全局 + 3 上下文关键字（`by`/`within`/`round`）、大小写词法分层、
//!   封禁 `@` / `;` / `/* */` / `+?` / `-?` / `*?` / 手写位宽 `u8..i128` / 遗留关键词；
//! - **单元 3**：下划线数字 `1_000_000`、精确小数、`30ms`/`100USD` 紧邻量纲字面量消歧、
//!   `{expr}` 字符串插值栈、三引号多行文本 `"""..."""` 与 `///` 文档 Trivia 无损保留；
//! - **单元 4（FE-02）**：双模式 `{ ... }` 主风格 + `:` 2 空格缩进兼容，固化三条无分号续行律，
//!   并在混写单行 `:` 与缩进块时硬报错 `E-SYN-MIXED-BLOCK-MODE`。

use serde::{Deserialize, Serialize};
use std::fmt;

pub use crate::omega_lexer::{
    FROZEN_OMEGA_KEYWORDS, OmegaKeyword, banned_legacy_keyword_hint, is_bidi_control,
};

/// Canonical P-1 frontend module superseding this legacy frontend (`ADR-072`/`ADR-073`).
pub const LEGACY_FRONTEND_SUPERSEDED_BY: &str = "frontend::p1_canonical";

/// 宪法冻结的 14 个全局关键字（一词一义，严格无歧义）。
pub const FROZEN_UNIFIED_KEYWORDS: [&str; 14] = [
    "always", "keep", "never", "when", "else", "check", "match", "for", "port", "bind", "unit",
    "decide", "true", "false",
];

/// 仅限有界 `for` 循环体内使用的 2 个循环控制词（类型为 `Never`）。
pub const LOOP_DOMAIN_KEYWORDS: [&str; 2] = ["break", "continue"];

/// FE-04：判断标识符是否为 `_helper` 模块私有名称（单 `_` 为通配符，不属于私有绑定）。
#[must_use]
pub fn is_module_private_ident(name: &str) -> bool {
    name.starts_with('_') && name.len() > 1
}

/// UAX #15 Stream-Safe 最大连续组合非起始标记数红线。
pub const STREAM_SAFE_MAX_COMBINERS: usize = 30;

/// 3 个上下文关键字（仅在对应语法槽位具备特殊语义，不侵占常规标识符）。
pub const CONTEXTUAL_KEYWORDS: [&str; 3] = ["by", "within", "round"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ContextKeyword {
    By,
    Within,
    Round,
}

impl ContextKeyword {
    pub fn from_ident(s: &str) -> Option<Self> {
        match s {
            "by" => Some(Self::By),
            "within" => Some(Self::Within),
            "round" => Some(Self::Round),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::By => "by",
            Self::Within => "within",
            Self::Round => "round",
        }
    }
}

/// 统一词法记号类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnifiedTokKind {
    Keyword(OmegaKeyword),
    KwCheck,
    KwFor,
    KwBreak,
    KwContinue,
    UpperIdent(String),
    LowerIdent(String),
    Underscore,

    IntLit(i128),
    DecLit(String),
    DurationLit(i64, String),
    UnitLit {
        amount: String,
        is_dec: bool,
        unit: String,
    },

    StrLit(String),
    StrStart(String),
    StrMid(String),
    StrEnd(String),

    Newline,
    Indent,
    Dedent,
    Eof,

    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LArrow,
    PlusEq,
    MinusEq,
    StarEq,

    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    AmpAmp,
    PipePipe,
    Bang,

    Eq,
    Colon,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,
    FatArrow,
    PipeGt,
    QuestionQuestion,
    Question,
    Pipe,

    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
}

/// 附着在词元旁路的无损结构化 Trivia（`//` 与 `///`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedDocComment {
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
    pub is_doc: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedToken {
    pub kind: UnifiedTokKind,
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedLexStream {
    pub tokens: Vec<UnifiedToken>,
    pub trivia_comments: Vec<UnifiedDocComment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedLexError {
    pub code: String,
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub fix_hint: String,
}

impl UnifiedLexError {
    pub fn new(
        code: impl Into<String>,
        line: usize,
        col: usize,
        start: usize,
        end: usize,
        message: impl Into<String>,
        fix_hint: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            line,
            col,
            start,
            end,
            message: message.into(),
            fix_hint: fix_hint.into(),
        }
    }
}

impl fmt::Display for UnifiedLexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (line {}, col {}; fix: {})",
            self.code, self.message, self.line, self.col, self.fix_hint
        )
    }
}

impl std::error::Error for UnifiedLexError {}

/// 无损 CST 词法项：保证精确覆盖输入 `[0..src.len())` 零丢字节且永不 panic。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LosslessTokenClass {
    Whitespace,
    Newline,
    LineComment,
    DocComment,
    Keyword,
    UpperIdent,
    LowerIdent,
    Underscore,
    Number,
    UnitNumber,
    StringLit,
    Punct,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LosslessLexItem<'a> {
    pub class: LosslessTokenClass,
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

/// 判断 Unicode 标量值是否属于非起始组合标记（直接复用 UAX #15 `unicode-normalization::canonical_combining_class`）。
fn is_combining_non_starter(ch: char) -> bool {
    unicode_normalization::char::canonical_combining_class(ch) != 0
}

/// 物理预检：拒绝 BOM、NUL、裸 CR、12 种 Bidi 控制符、Stream-Safe `K > 30` 与非 NFC 序列。
pub fn preflight_unified(source: &str) -> Result<(), UnifiedLexError> {
    if source.starts_with('\u{FEFF}') {
        return Err(UnifiedLexError::new(
            "E-LEX-UTF8-BOM",
            1,
            1,
            0,
            '\u{FEFF}'.len_utf8(),
            "UTF-8 BOM (U+FEFF) is forbidden at the start of Gift source",
            "remove the leading UTF-8 BOM bytes (EF BB BF)",
        ));
    }

    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut combining_run: usize = 0;
    let mut prev_char: Option<char> = None;
    let mut iter = source.char_indices().peekable();

    while let Some((byte_idx, ch)) = iter.next() {
        let char_end = byte_idx + ch.len_utf8();
        if ch == '\0' {
            return Err(UnifiedLexError::new(
                "E-LEX-NUL-BYTE",
                line,
                col,
                byte_idx,
                char_end,
                "NUL byte (U+0000) is forbidden in Gift source",
                "remove the NUL byte from source",
            ));
        }
        if ch == '\r' {
            if iter.peek().map(|&(_, c)| c) != Some('\n') {
                return Err(UnifiedLexError::new(
                    "E-LEX-BARE-CR",
                    line,
                    col,
                    byte_idx,
                    char_end,
                    "bare carriage return (`\\r`) is forbidden",
                    "normalize line endings to LF (`\\n`)",
                ));
            }
            prev_char = None;
            combining_run = 0;
            continue;
        }
        if is_bidi_control(ch) {
            return Err(UnifiedLexError::new(
                "E-LEX-BIDI",
                line,
                col,
                byte_idx,
                char_end,
                format!(
                    "Unicode Bidi control character U+{:04X} is forbidden (Trojan Source defense)",
                    ch as u32
                ),
                format!(
                    "remove U+{:04X} or escape as `\\u{{{:04X}}}` inside a string literal",
                    ch as u32, ch as u32
                ),
            ));
        }
        if is_combining_non_starter(ch) {
            combining_run += 1;
            if combining_run > STREAM_SAFE_MAX_COMBINERS {
                return Err(UnifiedLexError::new(
                    "E-SYN-STREAM-SAFE-OVERFLOW",
                    line,
                    col,
                    byte_idx,
                    char_end,
                    format!(
                        "Unicode Stream-Safe limit exceeded: > {STREAM_SAFE_MAX_COMBINERS} consecutive combining marks"
                    ),
                    "keep combining non-starters per base character at most 30",
                ));
            }
            // 先完整扫描当前组合附加符连串，确保 K > 30 的 Stream-Safe DoS 优先于单组合字符 NFC 判定
            let mut lookahead_run = combining_run;
            let mut la_iter = iter.clone();
            while let Some(&(_, next_ch)) = la_iter.peek() {
                if is_combining_non_starter(next_ch) {
                    lookahead_run += 1;
                    if lookahead_run > STREAM_SAFE_MAX_COMBINERS {
                        return Err(UnifiedLexError::new(
                            "E-SYN-STREAM-SAFE-OVERFLOW",
                            line,
                            col,
                            byte_idx,
                            char_end,
                            format!(
                                "Unicode Stream-Safe limit exceeded: > {STREAM_SAFE_MAX_COMBINERS} consecutive combining marks"
                            ),
                            "keep combining non-starters per base character at most 30",
                        ));
                    }
                    la_iter.next();
                } else {
                    break;
                }
            }
        } else {
            combining_run = 0;
        }
        let mut single_buf = [0u8; 4];
        let single_ok = unicode_normalization::is_nfc(ch.encode_utf8(&mut single_buf));
        let pair_ok = match prev_char {
            Some(p) if is_combining_non_starter(ch) || !ch.is_ascii() => {
                let mut pair_buf = [0u8; 8];
                let p_len = p.encode_utf8(&mut pair_buf).len();
                let c_len = ch.encode_utf8(&mut pair_buf[p_len..]).len();
                let pair_str = std::str::from_utf8(&pair_buf[..p_len + c_len]).unwrap_or("");
                unicode_normalization::is_nfc(pair_str)
            }
            _ => true,
        };
        if !single_ok || !pair_ok {
            return Err(UnifiedLexError::new(
                "E-SYN-NON-NFC",
                line,
                col,
                byte_idx,
                char_end,
                "source text is not in Unicode NFC canonical form (UAX #15)",
                "normalize the source file to UTF-8 NFC before compiling",
            ));
        }

        prev_char = Some(ch);
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }

    if !unicode_normalization::is_nfc_stream_safe(source) {
        return Err(UnifiedLexError::new(
            "E-SYN-STREAM-SAFE-OVERFLOW",
            1,
            1,
            0,
            source.len(),
            "Unicode Stream-Safe (UAX #15) limit exceeded",
            "normalize combining marks per starter to at most 30",
        ));
    }
    if !unicode_normalization::is_nfc(source) {
        return Err(UnifiedLexError::new(
            "E-SYN-NON-NFC",
            1,
            1,
            0,
            source.len(),
            "source text is not in Unicode NFC canonical form (UAX #15)",
            "normalize the source file to UTF-8 NFC before compiling",
        ));
    }

    Ok(())
}

/// 识别表层封禁的手写 Rust/旧版位宽及遗留噪声关键词。
pub fn banned_unified_noise_hint(word: &str) -> Option<(&'static str, &'static str)> {
    if matches!(
        word,
        "u8" | "u16" | "u32" | "u64" | "u128" | "i8" | "i16" | "i32" | "i64" | "i128" | "f32" | "f64"
    ) {
        return Some((
            "E-LEX-NO-MANUAL-BITWIDTH",
            "remove manual integer width annotation; express range bounds with `always` and let Gift synthesize tight widths",
        ));
    }
    match word {
        "perform" => Some((
            "E-LEX-NO-PERFORM-KW",
            "remove `perform`; invoke declared `port` operations directly as `PortName.op(...)`",
        )),
        "with" => Some((
            "E-LEX-NO-WITH-KW",
            "remove `with`; Gift infers transitive `port` capability requirements automatically",
        )),
        "if" => Some((
            "E-LEX-NO-IF-KW",
            "replace `if` with `when <cond> { ... } else { ... }`",
        )),
        _ => banned_legacy_keyword_hint(word),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StrLexMode {
    Interp {
        brace_depth: usize,
        is_triple: bool,
    },
}

fn ends_continuation_op(kind: &UnifiedTokKind) -> bool {
    matches!(
        kind,
        UnifiedTokKind::Plus
            | UnifiedTokKind::Minus
            | UnifiedTokKind::Star
            | UnifiedTokKind::Slash
            | UnifiedTokKind::Percent
            | UnifiedTokKind::Caret
            | UnifiedTokKind::EqEq
            | UnifiedTokKind::BangEq
            | UnifiedTokKind::Lt
            | UnifiedTokKind::Le
            | UnifiedTokKind::Gt
            | UnifiedTokKind::Ge
            | UnifiedTokKind::AmpAmp
            | UnifiedTokKind::PipePipe
            | UnifiedTokKind::PipeGt
            | UnifiedTokKind::QuestionQuestion
            | UnifiedTokKind::FatArrow
            | UnifiedTokKind::Eq
            | UnifiedTokKind::Comma
            | UnifiedTokKind::LArrow
            | UnifiedTokKind::PlusEq
            | UnifiedTokKind::MinusEq
            | UnifiedTokKind::StarEq
    )
}

/// 统一 Gift 词法分析主入口，返回含无损文档 Trivia 的确定性记号流。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn lex_unified(source: &str) -> Result<UnifiedLexStream, UnifiedLexError> {
    preflight_unified(source)?;

    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;

    let mut tokens: Vec<UnifiedToken> = Vec::new();
    let mut trivia_comments: Vec<UnifiedDocComment> = Vec::new();

    // 布局与定界栈：区分括号内换行抑制 与 花括号块 `{ ... }` / `:` 缩进块
    let mut paren_bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut indent_stack: Vec<usize> = vec![0];
    let mut line_indent: usize = 0;
    let mut at_line_start: bool = true;
    let mut line_has_tokens: bool = false;
    let mut line_had_inline_colon_stmt: bool = false;
    let mut current_header_indent: usize = 0;
    let mut continuation_active: bool = false;
    let mut mode_stack: Vec<StrLexMode> = Vec::new();

    while i < len {
        // 如正在内插字符串关闭引号后继续扫描剩余字符串段
        if let Some(StrLexMode::Interp { brace_depth: bd, is_triple }) = mode_stack.last().copied()
            && bd == 0
            && bytes[i] == b'}'
        {
            mode_stack.pop();
            i += 1;
            col += 1;
            let seg = scan_string_segment(
                source,
                &mut i,
                &mut line,
                &mut col,
                false,
                is_triple,
                &mut mode_stack,
            )?;
            tokens.push(seg);
            line_has_tokens = true;
            continue;
        }

        if at_line_start {
            let indent_start_col = col;
            let mut indent: usize = 0;
            while i < len {
                match bytes[i] {
                    b' ' => {
                        indent += 1;
                        i += 1;
                        col += 1;
                    }
                    b'\t' => {
                        if paren_bracket_depth > 0 {
                            indent += 1;
                            i += 1;
                            col += 1;
                        } else {
                            return Err(UnifiedLexError::new(
                                "E-LEX-TAB-INDENT",
                                line,
                                col,
                                i,
                                i + 1,
                                "tab character (`\\t`) is forbidden in indentation",
                                "use 2 spaces per indentation level",
                            ));
                        }
                    }
                    _ => break,
                }
            }

            if i >= len {
                break;
            }
            if bytes[i] == b'\r' && i + 1 < len && bytes[i + 1] == b'\n' {
                i += 2;
                line += 1;
                col = 1;
                continue;
            }
            if bytes[i] == b'\n' {
                i += 1;
                line += 1;
                col = 1;
                continue;
            }

            // 整行注释（保留 `///` 与 `//` 与 `#` Trivia，不改缩进栈）
            if (bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/') || bytes[i] == b'#' {
                let c_start = i;
                let c_line = line;
                let c_col = indent_start_col + indent;
                let is_doc = bytes[i] == b'/' && i + 2 < len && bytes[i + 2] == b'/';
                while i < len && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    let c = source[i..].chars().next().unwrap_or('\n');
                    i += c.len_utf8();
                    col += 1;
                }
                trivia_comments.push(UnifiedDocComment {
                    line: c_line,
                    col: c_col,
                    start: c_start,
                    end: i,
                    is_doc,
                    text: source[c_start..i].to_string(),
                });
                if i < len && bytes[i] == b'\r' && i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                    line += 1;
                    col = 1;
                } else if i < len && bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                }
                continue;
            }

            // FE-02 律 3b: 严禁在同一控制头混写单行 `:` 与缩进块
            if line_had_inline_colon_stmt && indent > current_header_indent {
                return Err(UnifiedLexError::new(
                    "E-SYN-MIXED-BLOCK-MODE",
                    line,
                    col,
                    i,
                    i + 1,
                    "cannot mix single-line `:` clause with an indented suite block",
                    "put all sibling clauses either indented below `:` or inside `{ ... }`",
                ));
            }
            line_had_inline_colon_stmt = false;

            at_line_start = false;
            line_indent = indent;

            let next_is_pipe = bytes[i] == b'|' && i + 1 < len && bytes[i + 1] == b'>';
            // FE-02 律 1 & 2：括号内或续行算符（含行首 |>）抑制切分与缩进波动
            if paren_bracket_depth > 0 || continuation_active || next_is_pipe {
                if next_is_pipe && matches!(tokens.last().map(|t| &t.kind), Some(UnifiedTokKind::Newline)) {
                    tokens.pop();
                }
                continuation_active = false;
            } else if brace_depth == 0 {
                // 顶层与冒号缩进模态的 INDENT / DEDENT 计算
                let top = *indent_stack.last().unwrap_or(&0);
                if indent > top {
                    indent_stack.push(indent);
                    tokens.push(UnifiedToken {
                        kind: UnifiedTokKind::Indent,
                        line,
                        col,
                        start: i,
                        end: i,
                    });
                } else if indent < top {
                    while let Some(&cur) = indent_stack.last() {
                        if cur > indent {
                            indent_stack.pop();
                            tokens.push(UnifiedToken {
                                kind: UnifiedTokKind::Dedent,
                                line,
                                col,
                                start: i,
                                end: i,
                            });
                        } else {
                            break;
                        }
                    }
                    let aligned = *indent_stack.last().unwrap_or(&0);
                    if aligned != indent {
                        return Err(UnifiedLexError::new(
                            "E-LEX-BAD-DEDENT",
                            line,
                            col,
                            i,
                            i + 1,
                            format!("inconsistent dedent to column {indent}; expected {aligned}"),
                            format!("align this line to {aligned} leading spaces"),
                        ));
                    }
                }
            } else {
                // 在花括号 `{ ... }` 内仍然尊重外层由 `:` 开启且在 `{` 前遗留的对齐：关闭后自动清理
                let _ = line_indent;
            }
        }

        let ch = bytes[i];
        if ch == b' ' || ch == b'\t' {
            i += 1;
            col += 1;
            continue;
        }

        // 行尾归一化与 FE-02 换行判定
        if (ch == b'\r' && i + 1 < len && bytes[i + 1] == b'\n') || ch == b'\n' {
            let nl_start = i;
            let nl_line = line;
            let nl_col = col;
            if ch == b'\r' {
                i += 2;
            } else {
                i += 1;
            }
            line += 1;
            col = 1;
            at_line_start = true;

            let last_continues = tokens
                .last()
                .is_some_and(|t| ends_continuation_op(&t.kind));

            if paren_bracket_depth > 0 || last_continues {
                continuation_active = true;
            } else if line_has_tokens {
                tokens.push(UnifiedToken {
                    kind: UnifiedTokKind::Newline,
                    line: nl_line,
                    col: nl_col,
                    start: nl_start,
                    end: i,
                });
            }
            line_has_tokens = false;
            continue;
        }

        // 行尾注释 // 与 /// 与 #
        if (ch == b'/' && i + 1 < len && bytes[i + 1] == b'/') || ch == b'#' {
            let c_start = i;
            let c_line = line;
            let c_col = col;
            let is_doc = ch == b'/' && i + 2 < len && bytes[i + 2] == b'/';
            while i < len && bytes[i] != b'\n' && bytes[i] != b'\r' {
                let c = source[i..].chars().next().unwrap_or('\n');
                i += c.len_utf8();
                col += 1;
            }
            trivia_comments.push(UnifiedDocComment {
                line: c_line,
                col: c_col,
                start: c_start,
                end: i,
                is_doc,
                text: source[c_start..i].to_string(),
            });
            continue;
        }

        // 封禁块注释 /* ... */
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            return Err(UnifiedLexError::new(
                "E-LEX-NO-BLOCK-COMMENT",
                line,
                col,
                i,
                i + 2,
                "block comments (`/* ... */`) are forbidden in Gift",
                "replace block comments with `//` or `///` line comments",
            ));
        }

        // 永久封禁 `@` 注解
        if ch == b'@' {
            return Err(UnifiedLexError::new(
                "E-SYN-NO-AT-ATTR",
                line,
                col,
                i,
                i + 1,
                "`@` attribute syntax is permanently forbidden in Gift",
                "express invariants via `always`/`keep`/`never`, boundaries via `port`/`bind`, and tests via `*.test.gift`",
            ));
        }

        // 永久封禁 `;` 语句分隔符
        if ch == b';' {
            return Err(UnifiedLexError::new(
                "E-SYN-SEMICOLON-FORBIDDEN",
                line,
                col,
                i,
                i + 1,
                "semicolons `;` are forbidden in unified Gift source",
                "use newlines or parentheses `(...)` continuation laws (FE-02) instead of `;`",
            ));
        }

        let tok_start = i;
        let tok_line = line;
        let tok_col = col;

        // 三引号多行文本 `"""..."""` 与普通字符串 `"..."`
        if ch == b'"' {
            let is_triple = i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"';
            if is_triple {
                i += 3;
                col += 3;
            } else {
                i += 1;
                col += 1;
            }
            let str_tok = scan_string_segment(
                source,
                &mut i,
                &mut line,
                &mut col,
                true,
                is_triple,
                &mut mode_stack,
            )?;
            let mut str_tok = str_tok;
            str_tok.line = tok_line;
            str_tok.col = tok_col;
            str_tok.start = tok_start;
            tokens.push(str_tok);
            line_has_tokens = true;
            continue;
        }

        // 数字、小数、时间间隔、紧邻量纲后缀 (`30ms`, `100USD`, `1_000_000`)
        if ch.is_ascii_digit() {
            let mut digits = String::new();
            let mut prev_underscore = false;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i] == b'_' {
                    if prev_underscore || digits.is_empty() || i + 1 >= len || !bytes[i + 1].is_ascii_digit() {
                        return Err(UnifiedLexError::new(
                            "E-LEX-INVALID-NUMBER",
                            tok_line,
                            tok_col,
                            tok_start,
                            i + 1,
                            "malformed underscore separator in integer literal",
                            "place single `_` strictly between digits (e.g. `1_000_000`)",
                        ));
                    }
                    prev_underscore = true;
                } else {
                    prev_underscore = false;
                    digits.push(bytes[i] as char);
                }
                i += 1;
                col += 1;
            }

            let mut is_dec = false;
            let mut full_num = digits.clone();
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                is_dec = true;
                i += 1;
                col += 1;
                let mut frac = String::new();
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    if bytes[i] != b'_' {
                        frac.push(bytes[i] as char);
                    }
                    i += 1;
                    col += 1;
                }
                full_num = format!("{digits}.{frac}");
            }

            // 紧邻量纲字面量：无任何空白间隔且后接字母
            if i < len && bytes[i].is_ascii_alphabetic() {
                let unit_start = i;
                while i < len && bytes[i].is_ascii_alphanumeric() {
                    i += 1;
                    col += 1;
                }
                let unit = &source[unit_start..i];
                if !is_dec && bytes[unit_start].is_ascii_lowercase() {
                    if unit == "d" {
                        return Err(UnifiedLexError::new(
                            "E-LEX-DURATION-NO-DAYS",
                            tok_line,
                            tok_col,
                            tok_start,
                            i,
                            format!("ambiguous calendar day literal `{}` is forbidden", &source[tok_start..i]),
                            "use explicit SI hours such as `24h`",
                        ));
                    }
                    if matches!(unit, "ns" | "us" | "ms" | "s" | "m" | "h") {
                        let val = full_num.parse::<i64>().map_err(|_| {
                            UnifiedLexError::new(
                                "E-LEX-INT-OVERFLOW",
                                tok_line,
                                tok_col,
                                tok_start,
                                i,
                                "duration literal overflows i64",
                                "use a smaller duration or larger SI unit",
                            )
                        })?;
                        tokens.push(UnifiedToken {
                            kind: UnifiedTokKind::DurationLit(val, unit.to_string()),
                            line: tok_line,
                            col: tok_col,
                            start: tok_start,
                            end: i,
                        });
                        line_has_tokens = true;
                        continue;
                    }
                    return Err(UnifiedLexError::new(
                        "E-LEX-INVALID-DURATION",
                        tok_line,
                        tok_col,
                        tok_start,
                        i,
                        format!("unknown lowercase unit/duration suffix `{unit}`"),
                        "use SI durations `ns|us|ms|s|m|h` or PascalCase unit like `100USD`",
                    ));
                }
                tokens.push(UnifiedToken {
                    kind: UnifiedTokKind::UnitLit {
                        amount: full_num,
                        is_dec,
                        unit: unit.to_string(),
                    },
                    line: tok_line,
                    col: tok_col,
                    start: tok_start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }

            if is_dec {
                tokens.push(UnifiedToken {
                    kind: UnifiedTokKind::DecLit(full_num),
                    line: tok_line,
                    col: tok_col,
                    start: tok_start,
                    end: i,
                });
            } else {
                let val = full_num.parse::<i128>().map_err(|_| {
                    UnifiedLexError::new(
                        "E-LEX-INT-OVERFLOW",
                        tok_line,
                        tok_col,
                        tok_start,
                        i,
                        "integer literal overflows i128",
                        "reduce literal value to i128 bounds",
                    )
                })?;
                tokens.push(UnifiedToken {
                    kind: UnifiedTokKind::IntLit(val),
                    line: tok_line,
                    col: tok_col,
                    start: tok_start,
                    end: i,
                });
            }
            line_has_tokens = true;
            continue;
        }

        // 标识符与 12+3 关键字及大小写分层（UAX #31 unicode-ident 边界感知 + M1 ASCII 命名契约）
        if ch.is_ascii_alphabetic()
            || ch == b'_'
            || (!ch.is_ascii()
                && source[i..]
                    .chars()
                    .next()
                    .is_some_and(unicode_ident::is_xid_start))
        {
            while i < len {
                let b = bytes[i];
                if b.is_ascii_alphanumeric() || b == b'_' {
                    i += 1;
                    col += 1;
                } else if !b.is_ascii()
                    && let Some(uc) = source[i..].chars().next()
                    && unicode_ident::is_xid_continue(uc)
                {
                    i += uc.len_utf8();
                    col += 1;
                } else {
                    break;
                }
            }
            let word = &source[tok_start..i];
            if !word.is_ascii() {
                return Err(UnifiedLexError::new(
                    "E-LEX-CASE-VIOLATION",
                    tok_line,
                    tok_col,
                    tok_start,
                    i,
                    format!("identifier `{word}` contains non-ASCII Unicode XID characters"),
                    "use pure ASCII PascalCase (types/entities) or snake_case (rules/fields)",
                ));
            }
            let kind = if word == "_" {
                UnifiedTokKind::Underscore
            } else if let Some(kw) = OmegaKeyword::from_ident(word) {
                UnifiedTokKind::Keyword(kw)
            } else if word == "check" {
                UnifiedTokKind::KwCheck
            } else if word == "for" {
                UnifiedTokKind::KwFor
            } else if word == "break" {
                UnifiedTokKind::KwBreak
            } else if word == "continue" {
                UnifiedTokKind::KwContinue
            } else if let Some((code, hint)) = banned_unified_noise_hint(word) {
                return Err(UnifiedLexError::new(
                    code,
                    tok_line,
                    tok_col,
                    tok_start,
                    i,
                    format!("legacy keyword or width `{word}` is banned in unified Gift"),
                    hint,
                ));
            } else if word.as_bytes()[0].is_ascii_uppercase() {
                if word.contains('_') {
                    return Err(UnifiedLexError::new(
                        "E-LEX-CASE-VIOLATION",
                        tok_line,
                        tok_col,
                        tok_start,
                        i,
                        format!("UpperIdent `{word}` must be PascalCase without `_`"),
                        "rename to PascalCase (e.g. `MaxAmount`)",
                    ));
                }
                UnifiedTokKind::UpperIdent(word.to_string())
            } else {
                // FE-04：允许前导单下划线 `_helper` 表示模块私有绑定，但仍强制 snake_case（禁 `__` 与尾部 `_`）
                let body_check = word.strip_prefix('_').unwrap_or(word);
                if body_check.is_empty()
                    || word.starts_with("__")
                    || body_check.bytes().any(|b| b.is_ascii_uppercase())
                    || body_check.contains("__")
                    || body_check.ends_with('_')
                {
                    return Err(UnifiedLexError::new(
                        "E-LEX-CASE-VIOLATION",
                        tok_line,
                        tok_col,
                        tok_start,
                        i,
                        format!("LowerIdent `{word}` must be strict snake_case (optional single leading `_` for module-private)"),
                        "use standalone `_` for wildcard or lowercase snake_case (`_helper` for module-private)",
                    ));
                }
                UnifiedTokKind::LowerIdent(word.to_string())
            };

            if matches!(
                kind,
                UnifiedTokKind::Keyword(OmegaKeyword::When | OmegaKeyword::Else | OmegaKeyword::Match)
                    | UnifiedTokKind::KwCheck
                    | UnifiedTokKind::KwFor
            ) && !line_has_tokens
            {
                current_header_indent = line_indent;
            }
            tokens.push(UnifiedToken {
                kind,
                line: tok_line,
                col: tok_col,
                start: tok_start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        // 双字符与单字符运算符/标点（显式拦截 +? -? *? /? %? 与 ?.）
        let two = if i + 1 < len { &source[i..i + 2] } else { "" };
        if two == "?." {
            return Err(UnifiedLexError::new(
                "E-SYN-FORBIDDEN-OPT-CHAIN",
                tok_line,
                tok_col,
                i,
                i + 2,
                "optional chaining operator `?.` is forbidden in Gift",
                "use explicit `match` or `check` instead of `?.`",
            ));
        }
        if matches!(two, "+?" | "-?" | "*?" | "/?" | "%?") {
            return Err(UnifiedLexError::new(
                "E-LEX-NO-CHECKED-OP",
                tok_line,
                tok_col,
                i,
                i + 2,
                format!("explicit checked operator `{two}` is banned in Gift"),
                "write plain arithmetic (`+`, `-`, `*`, `/`, `%`); Flow-SMT proves and erases checks",
            ));
        }

        if i + 2 < len && &source[i..i + 3] == "..=" {
            i += 3;
            col += 3;
            tokens.push(UnifiedToken {
                kind: UnifiedTokKind::DotDotEq,
                line: tok_line,
                col: tok_col,
                start: tok_start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        let two_kind = match two {
            "<-" => Some(UnifiedTokKind::LArrow),
            "+=" => Some(UnifiedTokKind::PlusEq),
            "-=" => Some(UnifiedTokKind::MinusEq),
            "*=" => Some(UnifiedTokKind::StarEq),
            "==" => Some(UnifiedTokKind::EqEq),
            "!=" => Some(UnifiedTokKind::BangEq),
            "<=" => Some(UnifiedTokKind::Le),
            ">=" => Some(UnifiedTokKind::Ge),
            "&&" => Some(UnifiedTokKind::AmpAmp),
            "||" => Some(UnifiedTokKind::PipePipe),
            "->" => Some(UnifiedTokKind::Arrow),
            "=>" => Some(UnifiedTokKind::FatArrow),
            "|>" => Some(UnifiedTokKind::PipeGt),
            "??" => Some(UnifiedTokKind::QuestionQuestion),
            ".." => Some(UnifiedTokKind::DotDot),
            _ => None,
        };
        if let Some(k) = two_kind {
            i += 2;
            col += 2;
            tokens.push(UnifiedToken {
                kind: k,
                line: tok_line,
                col: tok_col,
                start: tok_start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        let one_kind = match ch {
            b'+' => Some(UnifiedTokKind::Plus),
            b'-' => Some(UnifiedTokKind::Minus),
            b'*' => Some(UnifiedTokKind::Star),
            b'/' => Some(UnifiedTokKind::Slash),
            b'%' => Some(UnifiedTokKind::Percent),
            b'^' => Some(UnifiedTokKind::Caret),
            b'<' => Some(UnifiedTokKind::Lt),
            b'>' => Some(UnifiedTokKind::Gt),
            b'!' => Some(UnifiedTokKind::Bang),
            b'=' => Some(UnifiedTokKind::Eq),
            b':' => Some(UnifiedTokKind::Colon),
            b',' => Some(UnifiedTokKind::Comma),
            b'.' => Some(UnifiedTokKind::Dot),
            b'?' => Some(UnifiedTokKind::Question),
            b'|' => Some(UnifiedTokKind::Pipe),
            b'(' => {
                paren_bracket_depth += 1;
                Some(UnifiedTokKind::LParen)
            }
            b')' => {
                paren_bracket_depth = paren_bracket_depth.saturating_sub(1);
                Some(UnifiedTokKind::RParen)
            }
            b'[' => {
                paren_bracket_depth += 1;
                Some(UnifiedTokKind::LBracket)
            }
            b']' => {
                paren_bracket_depth = paren_bracket_depth.saturating_sub(1);
                Some(UnifiedTokKind::RBracket)
            }
            b'{' => {
                if let Some(StrLexMode::Interp { brace_depth: bd, .. }) = mode_stack.last_mut() {
                    *bd += 1;
                }
                brace_depth += 1;
                Some(UnifiedTokKind::LBrace)
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                if let Some(StrLexMode::Interp { brace_depth: bd, .. }) = mode_stack.last_mut() {
                    *bd = bd.saturating_sub(1);
                }
                Some(UnifiedTokKind::RBrace)
            }
            _ => None,
        };

        if let Some(kind) = one_kind {
            i += 1;
            col += 1;
            if kind == UnifiedTokKind::Colon {
                // 检查同一物理行后续是否还有非注释真实代码 -> 标记行内 `:`
                let mut probe = i;
                while probe < len && (bytes[probe] == b' ' || bytes[probe] == b'\t') {
                    probe += 1;
                }
                if probe < len
                    && bytes[probe] != b'\n'
                    && bytes[probe] != b'\r'
                    && bytes[probe] != b'#'
                    && !(bytes[probe] == b'/' && probe + 1 < len && bytes[probe + 1] == b'/')
                {
                    if matches!(
                        tokens.iter().rev().find(|t| t.line == tok_line).map(|t| &t.kind),
                        _
                    ) && tokens
                        .iter()
                        .any(|t| {
                            t.line == tok_line
                                && matches!(t.kind, UnifiedTokKind::Keyword(OmegaKeyword::When | OmegaKeyword::Else))
                        })
                    {
                        line_had_inline_colon_stmt = true;
                        current_header_indent = line_indent;
                    }
                }
            }
            tokens.push(UnifiedToken {
                kind,
                line: tok_line,
                col: tok_col,
                start: tok_start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        let bad_char = source[i..].chars().next().unwrap_or('?');
        return Err(UnifiedLexError::new(
            "E-LEX-UNEXPECTED-CHAR",
            tok_line,
            tok_col,
            tok_start,
            tok_start + bad_char.len_utf8(),
            format!("unexpected character `{bad_char}`"),
            "remove or replace unexpected character",
        ));
    }

    if let Some(StrLexMode::Interp { .. }) = mode_stack.last() {
        return Err(UnifiedLexError::new(
            "E-LEX-UNTERMINATED-INTERP",
            line,
            col,
            len,
            len,
            "unclosed `{expr}` string interpolation",
            "close interpolation expression with `}` and matching quote",
        ));
    }

    if !tokens.is_empty() && !matches!(tokens.last().map(|t| &t.kind), Some(UnifiedTokKind::Newline | UnifiedTokKind::Dedent)) {
        tokens.push(UnifiedToken {
            kind: UnifiedTokKind::Newline,
            line,
            col,
            start: len,
            end: len,
        });
    }
    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(UnifiedToken {
            kind: UnifiedTokKind::Dedent,
            line,
            col,
            start: len,
            end: len,
        });
    }
    tokens.push(UnifiedToken {
        kind: UnifiedTokKind::Eof,
        line,
        col,
        start: len,
        end: len,
    });

    Ok(UnifiedLexStream {
        tokens,
        trivia_comments,
    })
}

fn scan_string_segment(
    source: &str,
    i: &mut usize,
    line: &mut usize,
    col: &mut usize,
    is_start: bool,
    is_triple: bool,
    mode_stack: &mut Vec<StrLexMode>,
) -> Result<UnifiedToken, UnifiedLexError> {
    let seg_start = *i;
    let seg_line = *line;
    let seg_col = *col;
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = String::new();

    while *i < len {
        if is_triple {
            if *i + 2 < len && bytes[*i] == b'"' && bytes[*i + 1] == b'"' && bytes[*i + 2] == b'"' {
                *i += 3;
                *col += 3;
                let kind = if is_start {
                    UnifiedTokKind::StrLit(dedent_triple_quote(&out))
                } else {
                    UnifiedTokKind::StrEnd(out)
                };
                return Ok(UnifiedToken {
                    kind,
                    line: seg_line,
                    col: seg_col,
                    start: seg_start,
                    end: *i,
                });
            }
        } else if bytes[*i] == b'"' {
            *i += 1;
            *col += 1;
            let kind = if is_start {
                UnifiedTokKind::StrLit(out)
            } else {
                UnifiedTokKind::StrEnd(out)
            };
            return Ok(UnifiedToken {
                kind,
                line: seg_line,
                col: seg_col,
                start: seg_start,
                end: *i,
            });
        }

        if bytes[*i] == b'{' {
            *i += 1;
            *col += 1;
            mode_stack.push(StrLexMode::Interp {
                brace_depth: 0,
                is_triple,
            });
            let kind = if is_start {
                UnifiedTokKind::StrStart(out)
            } else {
                UnifiedTokKind::StrMid(out)
            };
            return Ok(UnifiedToken {
                kind,
                line: seg_line,
                col: seg_col,
                start: seg_start,
                end: *i,
            });
        }

        if bytes[*i] == b'\\' {
            *i += 1;
            *col += 1;
            if *i >= len {
                break;
            }
            match bytes[*i] {
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'\\' => out.push('\\'),
                b'"' => out.push('"'),
                b'{' => out.push('{'),
                b'}' => out.push('}'),
                b'u' => {
                    *i += 1;
                    *col += 1;
                    if *i >= len || bytes[*i] != b'{' {
                        return Err(UnifiedLexError::new(
                            "E-LEX-INVALID-ESCAPE",
                            *line,
                            *col,
                            *i,
                            *i,
                            "expected `{` after `\\u`",
                            "use `\\u{XXXX}`",
                        ));
                    }
                    *i += 1;
                    *col += 1;
                    let hex_start = *i;
                    while *i < len && bytes[*i] != b'}' {
                        *i += 1;
                        *col += 1;
                    }
                    if *i >= len {
                        return Err(UnifiedLexError::new(
                            "E-LEX-INVALID-ESCAPE",
                            *line,
                            *col,
                            hex_start,
                            *i,
                            "unterminated `\\u{...}` escape",
                            "close with `}`",
                        ));
                    }
                    let hex = &source[hex_start..*i];
                    let ch = u32::from_str_radix(hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .ok_or_else(|| {
                            UnifiedLexError::new(
                                "E-LEX-INVALID-ESCAPE",
                                *line,
                                *col,
                                hex_start,
                                *i,
                                format!("invalid Unicode scalar escape `\\u{{{hex}}}`"),
                                "provide valid scalar value",
                            )
                        })?;
                    out.push(ch);
                    *i += 1;
                    *col += 1;
                    continue;
                }
                other => {
                    return Err(UnifiedLexError::new(
                        "E-LEX-INVALID-ESCAPE",
                        *line,
                        *col,
                        *i,
                        *i + 1,
                        format!("unknown string escape `\\{}`", other as char),
                        "use `\\n`, `\\r`, `\\t`, `\\\\`, `\\\"`, `\\{`, `\\}`, or `\\u{XXXX}`",
                    ));
                }
            }
            *i += 1;
            *col += 1;
            continue;
        }

        if bytes[*i] == b'\r' && *i + 1 < len && bytes[*i + 1] == b'\n' {
            out.push('\n');
            *i += 2;
            *line += 1;
            *col = 1;
        } else if bytes[*i] == b'\n' {
            out.push('\n');
            *i += 1;
            *line += 1;
            *col = 1;
        } else {
            let Some(ch) = source[*i..].chars().next() else {
                break;
            };
            out.push(ch);
            *i += ch.len_utf8();
            *col += 1;
        }
    }

    Err(UnifiedLexError::new(
        "E-LEX-UNTERMINATED-STRING",
        seg_line,
        seg_col,
        seg_start,
        len,
        "unterminated string literal",
        if is_triple { "close with `\"\"\"`" } else { "close with `\"`" },
    ))
}

fn dedent_triple_quote(raw: &str) -> String {
    let trimmed_leading = raw.strip_prefix('\n').unwrap_or(raw);
    let lines: Vec<&str> = trimmed_leading.split('\n').collect();
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.bytes().take_while(|&b| b == b' ').count())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if l.len() >= min_indent && l.as_bytes()[..min_indent].iter().all(|&b| b == b' ') {
                &l[min_indent..]
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 零恐慌无损词法切分器，覆盖任意合法与畸形 UTF-8 文本的全部字节区间 `[0..src.len())`。
pub fn scan_lossless_tokens(src: &str) -> Vec<LosslessLexItem<'_>> {
    let mut items = Vec::new();
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;

    while pos < len {
        let start = pos;
        let s_line = line;
        let s_col = col;
        let b = bytes[pos];

        if b == b'\n' || (b == b'\r' && pos + 1 < len && bytes[pos + 1] == b'\n') {
            pos += if b == b'\r' { 2 } else { 1 };
            line += 1;
            col = 1;
            items.push(LosslessLexItem {
                class: LosslessTokenClass::Newline,
                text: &src[start..pos],
                start,
                end: pos,
                line: s_line,
                col: s_col,
            });
            continue;
        }

        if b == b' ' || b == b'\t' || b == b'\r' {
            while pos < len && (bytes[pos] == b' ' || bytes[pos] == b'\t' || bytes[pos] == b'\r') && !(bytes[pos] == b'\r' && pos + 1 < len && bytes[pos + 1] == b'\n') {
                pos += 1;
                col += 1;
            }
            items.push(LosslessLexItem {
                class: LosslessTokenClass::Whitespace,
                text: &src[start..pos],
                start,
                end: pos,
                line: s_line,
                col: s_col,
            });
            continue;
        }

        if (b == b'/' && pos + 1 < len && bytes[pos + 1] == b'/') || b == b'#' {
            let is_doc = b == b'/' && pos + 2 < len && bytes[pos + 2] == b'/';
            while pos < len && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
                let c = src[pos..].chars().next().unwrap_or('\n');
                pos += c.len_utf8();
                col += 1;
            }
            items.push(LosslessLexItem {
                class: if is_doc { LosslessTokenClass::DocComment } else { LosslessTokenClass::LineComment },
                text: &src[start..pos],
                start,
                end: pos,
                line: s_line,
                col: s_col,
            });
            continue;
        }

        if b == b'"' {
            let is_triple = pos + 2 < len && bytes[pos + 1] == b'"' && bytes[pos + 2] == b'"';
            pos += if is_triple { 3 } else { 1 };
            col += if is_triple { 3 } else { 1 };
            while pos < len {
                if bytes[pos] == b'\\' {
                    pos += 1;
                    col += 1;
                    if pos < len {
                        let c = src[pos..].chars().next().unwrap_or(' ');
                        if c == '\n' {
                            line += 1;
                            col = 1;
                        } else {
                            col += 1;
                        }
                        pos += c.len_utf8();
                    }
                    continue;
                }
                if is_triple {
                    if pos + 2 < len && bytes[pos] == b'"' && bytes[pos + 1] == b'"' && bytes[pos + 2] == b'"' {
                        pos += 3;
                        col += 3;
                        break;
                    }
                } else if bytes[pos] == b'"' {
                    pos += 1;
                    col += 1;
                    break;
                }
                let c = src[pos..].chars().next().unwrap_or(' ');
                if c == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                pos += c.len_utf8();
            }
            items.push(LosslessLexItem {
                class: LosslessTokenClass::StringLit,
                text: &src[start..pos],
                start,
                end: pos,
                line: s_line,
                col: s_col,
            });
            continue;
        }

        if b.is_ascii_digit() {
            while pos < len && (bytes[pos].is_ascii_digit() || bytes[pos] == b'_') {
                pos += 1;
                col += 1;
            }
            if pos + 1 < len && bytes[pos] == b'.' && bytes[pos + 1].is_ascii_digit() {
                pos += 1;
                col += 1;
                while pos < len && (bytes[pos].is_ascii_digit() || bytes[pos] == b'_') {
                    pos += 1;
                    col += 1;
                }
            }
            let has_unit = pos < len && bytes[pos].is_ascii_alphabetic();
            if has_unit {
                while pos < len && bytes[pos].is_ascii_alphanumeric() {
                    pos += 1;
                    col += 1;
                }
            }
            items.push(LosslessLexItem {
                class: if has_unit { LosslessTokenClass::UnitNumber } else { LosslessTokenClass::Number },
                text: &src[start..pos],
                start,
                end: pos,
                line: s_line,
                col: s_col,
            });
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            while pos < len && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
                col += 1;
            }
            let word = &src[start..pos];
            let class = if word == "_" {
                LosslessTokenClass::Underscore
            } else if FROZEN_UNIFIED_KEYWORDS.contains(&word) || LOOP_DOMAIN_KEYWORDS.contains(&word) {
                LosslessTokenClass::Keyword
            } else if word.as_bytes()[0].is_ascii_uppercase() {
                LosslessTokenClass::UpperIdent
            } else {
                LosslessTokenClass::LowerIdent
            };
            items.push(LosslessLexItem {
                class,
                text: word,
                start,
                end: pos,
                line: s_line,
                col: s_col,
            });
            continue;
        }

        // 多字符运算符（无损保留，永不报错 panic）
        let rem = &src[pos..];
        let step = if rem.starts_with("..=") {
            3
        } else if ["<-", "+=", "-=", "*=", "==", "!=", "<=", ">=", "&&", "||", "->", "=>", "|>", "??", ".."]
            .iter()
            .any(|p| rem.starts_with(p))
        {
            2
        } else {
            rem.chars().next().map_or(1, char::len_utf8)
        };
        let is_ascii_punct = b.is_ascii_punctuation();
        pos += step;
        col += 1;
        items.push(LosslessLexItem {
            class: if is_ascii_punct {
                LosslessTokenClass::Punct
            } else {
                LosslessTokenClass::Invalid
            },
            text: &src[start..pos],
            start,
            end: pos,
            line: s_line,
            col: s_col,
        });
    }

    items
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    #[test]
    fn enforces_stream_safe_k30_and_non_nfc_and_bidi() {
        let too_many = format!("a{}", "\u{0301}".repeat(31));
        let err = lex_unified(&too_many).unwrap_err();
        assert_eq!(err.code, "E-SYN-STREAM-SAFE-OVERFLOW");

        let decomposed = "caf\u{0065}\u{0301} = 1";
        let err_nfc = lex_unified(decomposed).unwrap_err();
        assert_eq!(err_nfc.code, "E-SYN-NON-NFC");

        let bidi = "x = \"\u{202E}bad\"";
        let err_bidi = lex_unified(bidi).unwrap_err();
        assert_eq!(err_bidi.code, "E-LEX-BIDI");
    }

    #[test]
    fn enforces_fe02_continuation_and_rejects_mixed_colon_indent() {
        let ok_pipe = "main() =\n  items\n    |> map(_ * 2)\n";
        let s = lex_unified(ok_pipe).expect("leading |> must continue");
        assert!(s.tokens.iter().any(|t| matches!(t.kind, UnifiedTokKind::PipeGt)));

        let ok_parens = "x = (\n  1 +\n  2\n)\n";
        assert!(lex_unified(ok_parens).is_ok());

        let mixed = "check(x) =\n  when x > 0: 1\n    y = 2\n";
        let err = lex_unified(mixed).unwrap_err();
        assert_eq!(err.code, "E-SYN-MIXED-BLOCK-MODE");
    }

    #[test]
    fn lexes_unit_literals_triple_quotes_interpolation_and_doc_trivia() {
        let src = "/// Vault docs\nVault {\n  cap = 100USD\n  ttl = 30ms\n  msg = \"bal={cap}\"\n  note = \"\"\"\n    hello\n  \"\"\"\n}\n";
        let stream = lex_unified(src).expect("valid tokens");
        assert_eq!(stream.trivia_comments.len(), 1);
        assert!(stream.trivia_comments[0].is_doc);
        assert!(stream.tokens.iter().any(|t| matches!(
            &t.kind,
            UnifiedTokKind::UnitLit { amount, is_dec: false, unit } if amount == "100" && unit == "USD"
        )));
        assert!(stream.tokens.iter().any(|t| matches!(
            &t.kind,
            UnifiedTokKind::DurationLit(30, u) if u == "ms"
        )));
        assert!(stream.tokens.iter().any(|t| matches!(&t.kind, UnifiedTokKind::StrStart(_))));
    }

    #[test]
    fn lossless_scanner_roundtrips_arbitrary_broken_input_zero_panics() {
        let broken = "\u{FEFF}@@;;; fn foo( { \0\r\n \"unterminated \u{202E} 🚀🦀";
        let items = scan_lossless_tokens(broken);
        let rebuilt: String = items.iter().map(|it| it.text).collect();
        assert_eq!(rebuilt, broken);
    }
}

/// Gift v2.4 Final Frozen 14-Keyword + `<-` + `[:]` Surface Lexical Recognizer (`SPEC-M1`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct V24SurfaceLexSummary {
    pub has_check_guard: bool,
    pub has_bounded_for: bool,
    pub has_loop_ctrl: bool,
    pub has_left_arrow_mutation: bool,
    pub has_empty_map_lit: bool,
    pub v24_keywords_seen: usize,
}

pub fn lex_v24_surface_summary(source: &str) -> V24SurfaceLexSummary {
    let mut s = V24SurfaceLexSummary::default();
    s.has_left_arrow_mutation = source.contains("<-");
    s.has_empty_map_lit = source.contains("[:]");
    for tok in source.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        match tok {
            "check" => { s.has_check_guard = true; s.v24_keywords_seen += 1; }
            "for" => { s.has_bounded_for = true; s.v24_keywords_seen += 1; }
            "break" | "continue" => { s.has_loop_ctrl = true; s.v24_keywords_seen += 1; }
            "always" | "keep" | "never" | "when" | "else" | "match" | "port" | "bind" | "unit" | "decide" | "true" | "false" => {
                s.v24_keywords_seen += 1;
            }
            _ => {}
        }
    }
    s
}

/// P-1 22 词零重载规范完整关键字表（16 全局 + 4 上下文 + 2 循环域）。
/// 与 `docs/spec/ref/tokens.json` 中 `keywords` 列表 22/22 逐项严格一致（`ADR-072` / `ADR-073`）。
pub const UNIFIED_P1_KEYWORDS_22: [&str; 22] = [
    // 16 global keywords
    "type",
    "fn",
    "port",
    "unit",
    "bind",
    "always",
    "keep",
    "never",
    "when",
    "else",
    "check",
    "match",
    "for",
    "decide",
    "true",
    "false",
    // 4 contextual keywords
    "in",
    "by",
    "within",
    "round",
    // 2 loop-domain keywords
    "break",
    "continue",
];

/// 判断给定词素是否属于 P-1 22 词零重载规范关键字集（`ADR-072` / `ADR-073`）。
#[must_use]
pub fn is_p1_zero_overload_keyword(lexeme: &str) -> bool {
    UNIFIED_P1_KEYWORDS_22.contains(&lexeme)
}

/// 判断给定词素是否属于已淘汰的臃肿/遗留关键字（`ADR-072` / `ADR-073`）。
#[must_use]
pub fn is_retired_bloated_keyword(lexeme: &str) -> bool {
    matches!(
        lexeme,
        "pub" | "let" | "var" | "if" | "while" | "return" | "as" | "decreases" | "with_lease"
    )
}

#[cfg(test)]
#[allow(deprecated)]
mod p1_zero_overload_tests {
    use super::{
        UNIFIED_P1_KEYWORDS_22, is_p1_zero_overload_keyword, is_retired_bloated_keyword,
    };

    #[test]
    fn p1_keywords_table_has_22_unique_entries_matching_ssot() {
        assert_eq!(UNIFIED_P1_KEYWORDS_22.len(), 22);
        for (i, &kw) in UNIFIED_P1_KEYWORDS_22.iter().enumerate() {
            assert!(is_p1_zero_overload_keyword(kw), "missing p1 keyword: {kw}");
            assert!(
                !is_retired_bloated_keyword(kw),
                "p1 keyword must not be classified as retired: {kw}"
            );
            for &other in &UNIFIED_P1_KEYWORDS_22[i + 1..] {
                assert_ne!(kw, other, "duplicate p1 keyword: {kw}");
            }
        }
        assert!(!is_p1_zero_overload_keyword("foo"));
        assert!(!is_p1_zero_overload_keyword(""));
    }

    #[test]
    fn retired_bloated_keywords_are_detected_and_disjoint_from_p1() {
        let retired = [
            "pub",
            "let",
            "var",
            "if",
            "while",
            "return",
            "as",
            "decreases",
            "with_lease",
        ];
        for kw in retired {
            assert!(
                is_retired_bloated_keyword(kw),
                "expected retired bloated keyword: {kw}"
            );
            assert!(
                !is_p1_zero_overload_keyword(kw),
                "retired keyword must not appear in P-1 22-keyword set: {kw}"
            );
        }
        assert!(!is_retired_bloated_keyword("bind"));
        assert!(!is_retired_bloated_keyword("when"));
        assert!(!is_retired_bloated_keyword("for"));
    }
}
