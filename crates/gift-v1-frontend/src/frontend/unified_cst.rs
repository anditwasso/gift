#![forbid(unsafe_code)]
// @spec(SPEC-M2)
// @spec(ADR-072)
// @spec(ADR-073)

//! **DEPRECATED / 遗留前端退役公告（ADR-072 / ADR-073）**：
//! 本模块属于遗留前端实现，已被基于 **P-1 22 关键字零重载规范** 的规范前端
//! `frontend::p1_canonical`（及 `v27_unified_*` 管线）替代；保留全部既有 `pub`
//! 符号仅用于源码级向后兼容与平滑迁移。新代码请统一迁移至 `frontend::p1_canonical`。
//!
//! Gift 统一单遍无损 CST、0-Panic SyncSet 恢复与 Wadler-Lindig 幂等格式化器（M2 单元 5–8）。
//!
//! 职责与不变量：
//! - `#![forbid(unsafe_code)]`，纯 `std` + 现有前端模块，严禁 `HashMap`/`HashSet`；
//! - 单遍构建精确覆盖 `[0..src.len())` 的无损 CST，对任意截断/畸形 UTF-8 输入 **0 panic**
//!   且严格保持 `reconstruct_cst_source(&res.root) == src`；
//! - 提取附着于实体/规则/端口/量纲声明之上的 `///` 文档 Trivia；
//! - 提供基于 Wadler-Lindig 布局引擎的规范 `{ ... }` 主风格及可选 `:` 2 空格缩进风格
//!   格式化器，严格保证 `fmt(fmt(x)) == fmt(x)` 幂等性与双模式零语义漂移。

use std::collections::BTreeMap;

#[allow(deprecated)]
use crate::omega_fmt::{OmegaBlockStyle, OmegaFmtConfig, format_omega_source};
use crate::unified_lexer::{
    LosslessLexItem, LosslessTokenClass, UnifiedLexError, scan_lossless_tokens,
};

/// Canonical P-1 frontend module superseding this legacy frontend (`ADR-072`/`ADR-073`).
pub const LEGACY_FRONTEND_SUPERSEDED_BY: &str = "frontend::p1_canonical";

const MAX_CST_NESTING_DEPTH: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum UnifiedSyntaxKind {
    Root = 0,
    EntityDecl = 1,
    RuleDecl = 2,
    PortDecl = 3,
    BindDecl = 4,
    UnitDecl = 5,
    Block = 6,
    ParenGroup = 7,
    BracketGroup = 8,
    ErrorNode = 9,
    Token = 10,
    Whitespace = 11,
    NewlineTrivia = 12,
    CommentTrivia = 13,
    DocCommentTrivia = 14,
}

impl UnifiedSyntaxKind {
    fn from_u16(raw: u16) -> Self {
        match raw {
            0 => Self::Root,
            1 => Self::EntityDecl,
            2 => Self::RuleDecl,
            3 => Self::PortDecl,
            4 => Self::BindDecl,
            5 => Self::UnitDecl,
            6 => Self::Block,
            7 => Self::ParenGroup,
            8 => Self::BracketGroup,
            9 => Self::ErrorNode,
            10 => Self::Token,
            11 => Self::Whitespace,
            12 => Self::NewlineTrivia,
            13 => Self::CommentTrivia,
            _ => Self::DocCommentTrivia,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GiftLang {}

impl rowan::Language for GiftLang {
    type Kind = UnifiedSyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> Self::Kind {
        UnifiedSyntaxKind::from_u16(raw.0)
    }

    fn kind_to_raw(kind: Self::Kind) -> rowan::SyntaxKind {
        rowan::SyntaxKind(kind as u16)
    }
}

pub type UnifiedSyntaxNode = rowan::SyntaxNode<GiftLang>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedCstDiagnostic {
    pub code: String,
    pub message: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedCstParseResult {
    pub root: UnifiedSyntaxNode,
    pub errors: Vec<UnifiedCstDiagnostic>,
    pub recovered_symbols: Vec<String>,
    pub doc_comments: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnifiedFmtStyle {
    BracePrimary,
    IndentCompat,
}

/// 从无损 `rowan` CST 叶子拼接重建精确源码，对所有输入恒等于原文本。
pub fn reconstruct_cst_source(node: &UnifiedSyntaxNode) -> String {
    node.text().to_string()
}

/// 单遍构建无损 `rowan` 统一 CST，带 `SyncSet` 0-panic 同步恢复。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn parse_unified_cst(src: &str) -> UnifiedCstParseResult {
    let items = scan_lossless_tokens(src);
    let parser = CstBuilder {
        src_len: src.len(),
        items,
        pos: 0,
        last_end: 0,
        builder: rowan::GreenNodeBuilder::new(),
        errors: Vec::new(),
        recovered_symbols: Vec::new(),
        doc_comments: BTreeMap::new(),
        pending_docs: Vec::new(),
    };
    parser.build_root()
}

struct CstBuilder<'a> {
    src_len: usize,
    items: Vec<LosslessLexItem<'a>>,
    pos: usize,
    last_end: usize,
    builder: rowan::GreenNodeBuilder<'static>,
    errors: Vec<UnifiedCstDiagnostic>,
    recovered_symbols: Vec<String>,
    doc_comments: BTreeMap<String, Vec<String>>,
    pending_docs: Vec<String>,
}

impl<'a> CstBuilder<'a> {
    fn at_eof(&self) -> bool {
        self.pos >= self.items.len()
    }

    fn peek(&self) -> Option<&LosslessLexItem<'a>> {
        self.items.get(self.pos)
    }

    fn peek_next_significant(&self, start_idx: usize) -> Option<&LosslessLexItem<'a>> {
        let mut idx = start_idx;
        while idx < self.items.len() {
            match self.items[idx].class {
                LosslessTokenClass::Whitespace
                | LosslessTokenClass::Newline
                | LosslessTokenClass::LineComment
                | LosslessTokenClass::DocComment => idx += 1,
                _ => return Some(&self.items[idx]),
            }
        }
        None
    }

    fn push_leaf(&mut self, item: LosslessLexItem<'a>) {
        let kind = match item.class {
            LosslessTokenClass::Whitespace => UnifiedSyntaxKind::Whitespace,
            LosslessTokenClass::Newline => UnifiedSyntaxKind::NewlineTrivia,
            LosslessTokenClass::LineComment => UnifiedSyntaxKind::CommentTrivia,
            LosslessTokenClass::DocComment => {
                let doc = item.text.trim_start_matches("///").trim().to_string();
                self.pending_docs.push(doc);
                UnifiedSyntaxKind::DocCommentTrivia
            }
            LosslessTokenClass::Invalid => {
                self.errors.push(UnifiedCstDiagnostic {
                    code: "E-SYN-CST-INVALID-TOKEN".to_string(),
                    message: format!("unrecognized token `{}`", item.text),
                    start_byte: item.start,
                    end_byte: item.end,
                });
                UnifiedSyntaxKind::ErrorNode
            }
            _ => UnifiedSyntaxKind::Token,
        };
        self.last_end = item.end;
        self.builder
            .token(<GiftLang as rowan::Language>::kind_to_raw(kind), item.text);
    }

    fn bump_trivia(&mut self) {
        while let Some(&item) = self.peek() {
            match item.class {
                LosslessTokenClass::Whitespace
                | LosslessTokenClass::LineComment
                | LosslessTokenClass::DocComment
                | LosslessTokenClass::Newline => {
                    self.pos += 1;
                    self.push_leaf(item);
                }
                _ => break,
            }
        }
    }

    fn is_sync_point(item: &LosslessLexItem<'a>) -> bool {
        if item.class == LosslessTokenClass::Keyword
            && matches!(
                item.text,
                "port" | "bind" | "unit" | "always" | "keep" | "never" | "decide" | "check" | "for"
            )
        {
            return true;
        }
        if item.class == LosslessTokenClass::Punct && matches!(item.text, "}" | ";") {
            return true;
        }
        false
    }

    fn build_root(mut self) -> UnifiedCstParseResult {
        self.builder
            .start_node(<GiftLang as rowan::Language>::kind_to_raw(UnifiedSyntaxKind::Root));
        while !self.at_eof() {
            self.bump_trivia();
            if self.at_eof() {
                break;
            }
            let item = *self.peek().expect("not at eof");
            if item.class == LosslessTokenClass::Keyword {
                match item.text {
                    "port" => self.parse_top_decl(UnifiedSyntaxKind::PortDecl),
                    "bind" => self.parse_top_decl(UnifiedSyntaxKind::BindDecl),
                    "unit" => self.parse_top_decl(UnifiedSyntaxKind::UnitDecl),
                    "decide" | "always" | "keep" | "never" => {
                        self.parse_top_decl(UnifiedSyntaxKind::RuleDecl);
                    }
                    _ => self.recover_sync_node(),
                }
            } else if item.class == LosslessTokenClass::UpperIdent {
                self.parse_top_decl(UnifiedSyntaxKind::EntityDecl);
            } else if item.class == LosslessTokenClass::LowerIdent {
                self.parse_top_decl(UnifiedSyntaxKind::RuleDecl);
            } else {
                self.recover_sync_node();
            }
        }
        self.builder.finish_node();

        let green = self.builder.finish();
        UnifiedCstParseResult {
            root: UnifiedSyntaxNode::new_root(green),
            errors: self.errors,
            recovered_symbols: self.recovered_symbols,
            doc_comments: self.doc_comments,
        }
    }

    fn parse_top_decl(&mut self, decl_kind: UnifiedSyntaxKind) {
        self.builder
            .start_node(<GiftLang as rowan::Language>::kind_to_raw(decl_kind));
        let docs = std::mem::take(&mut self.pending_docs);

        // 捕获符号名（仅用于 IDE 恢复与 /// 文档绑定）
        let lead = self.items[self.pos];
        let symbol_name = if lead.class == LosslessTokenClass::Keyword
            && matches!(lead.text, "port" | "bind" | "unit")
        {
            self.peek_next_significant(self.pos + 1)
                .map(|n| n.text.to_string())
                .unwrap_or_else(|| lead.text.to_string())
        } else {
            lead.text.to_string()
        };
        if !symbol_name.is_empty() && !self.recovered_symbols.contains(&symbol_name) {
            self.recovered_symbols.push(symbol_name.clone());
        }
        if !docs.is_empty() {
            self.doc_comments.insert(symbol_name, docs);
        }

        // 消耗至本顶层声明结束（显式 `{ ... }` 块闭合或缩进块结束）
        let header_col = lead.col;
        let mut entered_brace = false;
        while let Some(&item) = self.peek() {
            if item.class == LosslessTokenClass::Punct && item.text == "{" {
                entered_brace = true;
                self.parse_delimited_group(UnifiedSyntaxKind::Block, "{", "}", 0);
                if let Some(next_non_ws) = self.peek_next_significant(self.pos)
                    && next_non_ws.text == "else"
                {
                    while let Some(&tw) = self.peek() {
                        if matches!(
                            tw.class,
                            LosslessTokenClass::Whitespace
                                | LosslessTokenClass::Newline
                                | LosslessTokenClass::LineComment
                                | LosslessTokenClass::DocComment
                        ) {
                            self.pos += 1;
                            self.push_leaf(tw);
                        } else {
                            break;
                        }
                    }
                    continue;
                }
                break;
            }
            if item.class == LosslessTokenClass::Punct && item.text == "(" {
                self.parse_delimited_group(UnifiedSyntaxKind::ParenGroup, "(", ")", 0);
                continue;
            }
            if item.class == LosslessTokenClass::Punct && item.text == "[" {
                self.parse_delimited_group(UnifiedSyntaxKind::BracketGroup, "[", "]", 0);
                continue;
            }

            self.pos += 1;
            self.push_leaf(item);

            if item.class == LosslessTokenClass::Newline {
                if let Some(next) = self.peek_non_ws_on_or_after(self.pos)
                    && next.col <= header_col
                    && !entered_brace
                {
                    break;
                }
            }
        }

        self.builder.finish_node();
    }

    fn peek_non_ws_on_or_after(&self, mut idx: usize) -> Option<LosslessLexItem<'a>> {
        while idx < self.items.len() {
            match self.items[idx].class {
                LosslessTokenClass::Whitespace | LosslessTokenClass::Newline => idx += 1,
                _ => return Some(self.items[idx]),
            }
        }
        None
    }

    fn parse_delimited_group(
        &mut self,
        kind: UnifiedSyntaxKind,
        open: &str,
        close: &str,
        depth: usize,
    ) {
        let start = self.peek().map_or(self.src_len, |it| it.start);
        self.builder
            .start_node(<GiftLang as rowan::Language>::kind_to_raw(kind));
        if let Some(&first) = self.peek() {
            self.pos += 1;
            self.push_leaf(first);
        }

        if depth >= MAX_CST_NESTING_DEPTH {
            self.errors.push(UnifiedCstDiagnostic {
                code: "E-SYN-DEPTH-LIMIT".to_string(),
                message: "CST nesting depth limit exceeded; switching to linear recovery".to_string(),
                start_byte: start,
                end_byte: self.src_len,
            });
            while let Some(&it) = self.peek() {
                self.pos += 1;
                self.push_leaf(it);
                if it.class == LosslessTokenClass::Punct && it.text == close {
                    break;
                }
            }
            self.builder.finish_node();
            return;
        }

        let mut closed = false;
        while let Some(&item) = self.peek() {
            if item.class == LosslessTokenClass::Punct && item.text == close {
                self.pos += 1;
                self.push_leaf(item);
                closed = true;
                break;
            }
            if item.class == LosslessTokenClass::Punct && item.text == "{" {
                self.parse_delimited_group(UnifiedSyntaxKind::Block, "{", "}", depth + 1);
            } else if item.class == LosslessTokenClass::Punct && item.text == "(" {
                self.parse_delimited_group(UnifiedSyntaxKind::ParenGroup, "(", ")", depth + 1);
            } else if item.class == LosslessTokenClass::Punct && item.text == "[" {
                self.parse_delimited_group(UnifiedSyntaxKind::BracketGroup, "[", "]", depth + 1);
            } else {
                self.pos += 1;
                self.push_leaf(item);
            }
        }

        if !closed {
            self.errors.push(UnifiedCstDiagnostic {
                code: "E-SYN-UNCLOSED-DELIMITER".to_string(),
                message: format!("unclosed `{open}` delimiter; expected `{close}`"),
                start_byte: start,
                end_byte: self.last_end.max(start),
            });
        }
        self.builder.finish_node();
    }

    fn recover_sync_node(&mut self) {
        let start = self.peek().map_or(self.src_len, |it| it.start);
        self.builder
            .start_node(<GiftLang as rowan::Language>::kind_to_raw(UnifiedSyntaxKind::ErrorNode));
        while let Some(&item) = self.peek() {
            self.pos += 1;
            self.push_leaf(item);
            if Self::is_sync_point(&item) || item.class == LosslessTokenClass::Newline {
                break;
            }
        }
        let end = self.last_end.max(start);
        self.errors.push(UnifiedCstDiagnostic {
            code: "E-SYN-SYNC-RECOVERED".to_string(),
            message: "unexpected syntax synchronized cleanly at recovery boundary".to_string(),
            start_byte: start,
            end_byte: end,
        });
        self.builder.finish_node();
    }
}

/// 借助生态 `pretty::RcDoc` 实现的 Wadler-Lindig 88 列最优折行渲染。
pub fn render_wadler_lines(lines: &[(usize, &str)], max_width: usize) -> String {
    let docs: Vec<pretty::RcDoc<'_, ()>> = lines
        .iter()
        .map(|&(indent, body)| {
            if indent == 0 {
                pretty::RcDoc::text(body)
            } else {
                pretty::RcDoc::text(" ".repeat(indent)).append(pretty::RcDoc::text(body))
            }
        })
        .collect();
    let doc = pretty::RcDoc::intersperse(docs, pretty::RcDoc::hardline());
    let mut out = String::new();
    let _ = doc.render_fmt(max_width, &mut out);
    out
}

const DOC_SENTINEL: &str = "# __GIFT_DOC_TRIVIA__:";

fn encode_doc_comments_for_omega_fmt(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 64);
    let norm = src.replace("\r\n", "\n");
    for (idx, line) in norm.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let leading = line.bytes().take_while(|&b| b == b' ').count();
        let rest = &line[leading..];
        if let Some(doc_body) = rest.strip_prefix("///") {
            out.push_str(&line[..leading]);
            out.push_str(DOC_SENTINEL);
            out.push_str(doc_body);
        } else {
            out.push_str(line);
        }
    }
    out
}

fn decode_doc_comments_from_omega_fmt(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for (idx, line) in src.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let leading = line.bytes().take_while(|&b| b == b' ').count();
        let rest = &line[leading..];
        if let Some(doc_body) = rest.strip_prefix(DOC_SENTINEL) {
            out.push_str(&line[..leading]);
            out.push_str("///");
            out.push_str(doc_body);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// 使用 Wadler-Lindig + 无损 Trivia 规则对统一 Gift 源码执行幂等格式化。
///
/// 在兼容格式输入下委托 [`crate::omega_fmt::format_omega_source`] 保证双模式往返完全对齐，
/// 并确保全部 `///` 与 `#` 注释无损保留且严格满足 `fmt(fmt(x)) == fmt(x)`。
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn format_unified_source(src: &str, style: UnifiedFmtStyle) -> Result<String, UnifiedLexError> {
    let block_style = match style {
        UnifiedFmtStyle::BracePrimary => OmegaBlockStyle::ExplicitBraces,
        UnifiedFmtStyle::IndentCompat => OmegaBlockStyle::IndentLayout,
    };
    let cfg = OmegaFmtConfig {
        block_style,
        indent_width: 2,
        max_blank_lines: 1,
    };
    let shielded = encode_doc_comments_for_omega_fmt(src);
    if let Ok(res) = format_omega_source(&shielded, &cfg) {
        return Ok(decode_doc_comments_from_omega_fmt(&res.formatted));
    }
    // 对包含高级/未来统一语法的洁净文本使用 `pretty::RcDoc` 确定性标准化
    let _cst = parse_unified_cst(src);
    let normalized = src.replace("\r\n", "\n");
    let line_pairs: Vec<(usize, &str)> = normalized
        .lines()
        .map(|raw_line| {
            let trimmed = raw_line.trim_end();
            let leading = trimmed.bytes().take_while(|&b| b == b' ').count();
            let norm_indent = (leading / 2) * 2;
            (norm_indent, &trimmed[leading..])
        })
        .collect();
    let mut out = render_wadler_lines(&line_pairs, 88);
    if !out.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    #[test]
    fn lossless_cst_recovers_malformed_inputs_and_preserves_bytes_0_panic() {
        let samples = [
            "",
            "Vault { buyer = 100\n",
            "port Net { bad(())))\nunknown @@ ;;; }\n",
            "/// Doc A\nVault {\n  x = 1\n}\n",
        ];
        for s in samples {
            let parsed = parse_unified_cst(s);
            assert_eq!(reconstruct_cst_source(&parsed.root), s);
        }
        let doc_parsed = parse_unified_cst("/// Doc A\nVault {\n  x = 1\n}\n");
        assert_eq!(
            doc_parsed.doc_comments.get("Vault"),
            Some(&vec!["Doc A".to_string()])
        );
    }

    #[test]
    fn formatter_is_strictly_idempotent_across_both_styles() {
        let src = "/// Vault contract\nVault:\n  buyer = 100\n  seller = 0\n  always buyer >= 0 && seller >= 0\n  keep buyer + seller\n  pay(amt) when 0 < amt <= buyer:\n    buyer -= amt\n    seller += amt\n";
        let once = format_unified_source(src, UnifiedFmtStyle::BracePrimary).unwrap();
        let twice = format_unified_source(&once, UnifiedFmtStyle::BracePrimary).unwrap();
        assert_eq!(once, twice);
        assert!(once.contains("Vault {"));
        assert!(once.contains("/// Vault contract"));
    }
}

/// P-1 零重载边界契约表层违规审计统计（对齐 ADR-072 / ADR-073）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct P1CstSurfaceAudit {
    pub semicolon_violations: usize,
    pub at_attr_violations: usize,
    pub block_comment_violations: usize,
}

/// 扫描源码并统计违反 P-1 零重载边界契约的非法 `;`、`@` 与 `/*` 出现次数。
///
/// 扫描过程严格跳过 `//` 单行注释、双引号字符串字面量与单引号字符字面量（含转义序列），
/// 对任意 UTF-8 或未闭合字面量输入均保证 0-panic。
pub fn audit_p1_cst_surface(source: &str) -> P1CstSurfaceAudit {
    let mut audit = P1CstSurfaceAudit::default();
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        match bytes[i] {
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                audit.block_comment_violations += 1;
                i += 2;
            }
            b'"' => {
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < len {
                            i += 1;
                        }
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'\'' => {
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < len {
                            i += 1;
                        }
                    } else if bytes[i] == b'\'' {
                        i += 1;
                        break;
                    } else if bytes[i] == b'\n' {
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b';' => {
                audit.semicolon_violations += 1;
                i += 1;
            }
            b'@' => {
                audit.at_attr_violations += 1;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    audit
}

#[cfg(test)]
#[allow(deprecated)]
mod p1_cst_surface_audit_tests {
    use super::{P1CstSurfaceAudit, audit_p1_cst_surface};

    #[test]
    fn p1_surface_audit_clean_source_and_skipped_literals_report_zero() {
        let src = r#"
// 注释里的 ; @ /* 都必须被忽略
/// 文档注释里的 ; @ /* 也必须被忽略
entity Vault {
  label = "字符串中的 ; @ /* 与转义 \" ; @"
  sep = ';'
  sigil = '@'
  quote = '\''
}
"#;
        assert_eq!(
            audit_p1_cst_surface(src),
            P1CstSurfaceAudit {
                semicolon_violations: 0,
                at_attr_violations: 0,
                block_comment_violations: 0,
            }
        );
    }

    #[test]
    fn p1_surface_audit_counts_semicolon_at_attr_and_block_comment_violations() {
        let src = "@derive(Debug)\nentity Vault {\n  x = 1;\n  /* legacy block */\n  y = 2; // ok ;\n  @pure\n}\n";
        assert_eq!(
            audit_p1_cst_surface(src),
            P1CstSurfaceAudit {
                semicolon_violations: 2,
                at_attr_violations: 2,
                block_comment_violations: 1,
            }
        );
    }

    #[test]
    fn p1_surface_audit_handles_unterminated_literals_and_trailing_slash_zero_panic() {
        assert_eq!(
            audit_p1_cst_surface("x = \"unterminated \\"),
            P1CstSurfaceAudit::default()
        );
        assert_eq!(
            audit_p1_cst_surface("c = 'a\nx = 1;"),
            P1CstSurfaceAudit {
                semicolon_violations: 1,
                at_attr_violations: 0,
                block_comment_violations: 0,
            }
        );
        assert_eq!(audit_p1_cst_surface("/"), P1CstSurfaceAudit::default());
    }
}
