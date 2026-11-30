//! Compact 8-byte `GFTSPAN1` source spans (`DebugSpan`), file-qualified [`Span`],
//! and O(log N) UTF-8/UTF-16 [`LineIndex`] mapping.
//!
//! Matches `upq_spine_v1.json::soa_side_tables[debug_spans]` (`elem_size = 8`, `align = 8`)
//! and `01_LEXER_GRAMMAR_21WORD_AND_FMT.md` (`u32::MAX` max source file length).

use core::mem::{align_of, offset_of, size_of};

/// Magic bytes for `GFTSPAN1` source-map tables.
pub const GFTSPAN1_MAGIC: [u8; 8] = *b"GFTSPAN1";

/// Compact 32-bit identifier for a source file in a compilation unit.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct FileId(pub u32);

impl FileId {
    /// Sentinel dummy file identifier (`0`).
    pub const DUMMY: Self = Self(0);

    /// Returns the raw `u32` file index.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Zero-based UTF-8 byte offset within a source file.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct BytePos(pub u32);

impl BytePos {
    /// Zero byte offset (`0`).
    pub const ZERO: Self = Self(0);

    /// Returns the raw `u32` byte offset.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// File-qualified half-open UTF-8 byte span `[start, end)`.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct Span {
    /// Owning source file identifier.
    pub file: FileId,
    /// Inclusive starting byte offset.
    pub start: u32,
    /// Exclusive ending byte offset (`start <= end`).
    pub end: u32,
}

impl Span {
    /// Empty dummy span at `(FileId(0), 0..0)`.
    pub const DUMMY: Self = Self {
        file: FileId::DUMMY,
        start: 0,
        end: 0,
    };

    /// Constructs a validated span, returning `None` if `start > end`.
    #[must_use]
    pub const fn new(file: FileId, start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { file, start, end })
        } else {
            None
        }
    }

    /// Constructs a file-qualified [`Span`] from a [`FileId`] and [`DebugSpan`].
    #[must_use]
    pub const fn from_debug_span(file: FileId, span: DebugSpan) -> Self {
        Self {
            file,
            start: span.start,
            end: span.end,
        }
    }

    /// Strips the [`FileId`] to obtain a compact 8-byte [`DebugSpan`].
    #[must_use]
    pub const fn to_debug_span(self) -> DebugSpan {
        DebugSpan {
            start: self.start,
            end: self.end,
        }
    }

    /// Returns the starting byte position.
    #[must_use]
    pub const fn start_pos(self) -> BytePos {
        BytePos(self.start)
    }

    /// Returns the ending byte position.
    #[must_use]
    pub const fn end_pos(self) -> BytePos {
        BytePos(self.end)
    }

    /// Returns the byte length `end - start` (saturating to `0` if malformed).
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` when `start >= end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` if `byte_offset` lies within `[start, end)`.
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        byte_offset >= self.start && byte_offset < self.end
    }

    /// Returns the smallest span covering both `self` and `other` if they belong to
    /// the same file, or `None` if their [`FileId`]s differ.
    #[must_use]
    pub const fn merge(self, other: Self) -> Option<Self> {
        if self.file.0 != other.file.0 {
            return None;
        }
        let start = if self.start < other.start {
            self.start
        } else {
            other.start
        };
        let end = if self.end > other.end {
            self.end
        } else {
            other.end
        };
        Some(Self {
            file: self.file,
            start,
            end,
        })
    }
}

impl From<DebugSpan> for Span {
    fn from(span: DebugSpan) -> Self {
        Self::from_debug_span(FileId::DUMMY, span)
    }
}

/// Compact 8-byte half-open UTF-8 byte span `[start, end)` within a source file.
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct DebugSpan {
    /// Inclusive starting byte offset.
    pub start: u32,
    /// Exclusive ending byte offset (`start <= end`).
    pub end: u32,
}

impl DebugSpan {
    /// Empty dummy span at byte offset `0..0`.
    pub const DUMMY: Self = Self { start: 0, end: 0 };

    /// Constructs a validated span, returning `None` if `start > end`.
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { start, end })
        } else {
            None
        }
    }

    /// Returns the byte length `end - start` (saturating to `0` if malformed).
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` when `start >= end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` if `byte_offset` lies within `[start, end)`.
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        byte_offset >= self.start && byte_offset < self.end
    }

    /// Returns the smallest span covering both `self` and `other`.
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        let start = if self.start < other.start {
            self.start
        } else {
            other.start
        };
        let end = if self.end > other.end {
            self.end
        } else {
            other.end
        };
        Self { start, end }
    }

    /// Serializes to 8 little-endian bytes.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 8] {
        let s = self.start.to_le_bytes();
        let e = self.end.to_le_bytes();
        [s[0], s[1], s[2], s[3], e[0], e[1], e[2], e[3]]
    }

    /// Deserializes from 8 little-endian bytes, rejecting inverted spans (`start > end`).
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 8]) -> Option<Self> {
        let start = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let end = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        Self::new(start, end)
    }
}

const _: () = {
    assert!(size_of::<DebugSpan>() == 8);
    assert!(align_of::<DebugSpan>() == 8);
    assert!(offset_of!(DebugSpan, start) == 0);
    assert!(offset_of!(DebugSpan, end) == 4);
};

/// Zero-based line and column position in both UTF-8 bytes and UTF-16 code units.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct LineCol {
    /// Zero-based line number.
    pub line: u32,
    /// Zero-based UTF-8 code unit (byte) column within the line.
    pub col_utf8: u32,
    /// Zero-based UTF-16 code unit column within the line (LSP 3.17 compatible).
    pub col_utf16: u32,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct WideChar {
    /// Byte offset of the character relative to the start of its line.
    start: u32,
    /// UTF-8 byte length (`2..=4`).
    len_utf8: u8,
    /// UTF-16 code unit length (`1` or `2`).
    len_utf16: u8,
}

/// Precomputed line-start table supporting O(log N) binary search from byte offset
/// to 0-based [`LineCol`] (both UTF-8 byte column and UTF-16 code unit column).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LineIndex {
    len: u32,
    line_starts: Vec<u32>,
    /// Sparse per-line metadata for lines containing non-ASCII characters,
    /// sorted by ascending line number.
    wide_lines: Vec<(u32, Vec<WideChar>)>,
    /// Optional source file URI for SARIF/LSP reporting.
    uri: Option<String>,
}

impl LineIndex {
    /// Builds a [`LineIndex`] for `src`.
    #[must_use]
    pub fn new(src: &str) -> Self {
        Self::build(src, None)
    }

    /// Builds a [`LineIndex`] for `src` associated with a file URI (e.g. `"src/main.gift"`).
    #[must_use]
    pub fn with_uri(src: &str, uri: impl Into<String>) -> Self {
        Self::build(src, Some(uri.into()))
    }

    fn build(src: &str, uri: Option<String>) -> Self {
        let len = u32::try_from(src.len()).unwrap_or(u32::MAX);
        let mut line_starts = vec![0u32];
        let mut wide_lines: Vec<(u32, Vec<WideChar>)> = Vec::new();

        let mut current_line: u32 = 0;
        let mut current_line_start: usize = 0;
        let mut current_wide: Vec<WideChar> = Vec::new();

        for (byte_idx, ch) in src.char_indices() {
            if byte_idx >= u32::MAX as usize {
                break;
            }
            if ch == '\n' {
                if !current_wide.is_empty() {
                    wide_lines.push((current_line, core::mem::take(&mut current_wide)));
                }
                let next_start = byte_idx + 1;
                if let Ok(next_u32) = u32::try_from(next_start) {
                    line_starts.push(next_u32);
                    current_line = current_line.saturating_add(1);
                    current_line_start = next_start;
                }
            } else if !ch.is_ascii() {
                let start_in_line =
                    u32::try_from(byte_idx.saturating_sub(current_line_start)).unwrap_or(u32::MAX);
                current_wide.push(WideChar {
                    start: start_in_line,
                    len_utf8: ch.len_utf8() as u8,
                    len_utf16: ch.len_utf16() as u8,
                });
            }
        }

        if !current_wide.is_empty() {
            wide_lines.push((current_line, current_wide));
        }

        Self {
            len,
            line_starts,
            wide_lines,
            uri,
        }
    }

    /// Returns the optional source file URI associated with this index.
    #[must_use]
    pub fn uri(&self) -> Option<&str> {
        self.uri.as_deref()
    }

    /// Returns the total indexed byte length.
    #[must_use]
    pub const fn len(&self) -> u32 {
        self.len
    }

    /// Returns `true` if the indexed source is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the total number of lines (at least 1, even for an empty file).
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Returns the starting byte offset of a 0-based `line`, if it exists.
    #[must_use]
    pub fn line_start(&self, line: u32) -> Option<u32> {
        self.line_starts.get(line as usize).copied()
    }

    /// Maps a UTF-8 byte offset to a 0-based [`LineCol`] using O(log N) binary search.
    ///
    /// Offsets past the end of the file are clamped to the EOF position.
    #[must_use]
    pub fn line_col(&self, byte_offset: u32) -> LineCol {
        let clamped = byte_offset.min(self.len);
        // `line_starts` always contains `0` at index 0, so `partition_point` is >= 1.
        let line_idx = self.line_starts.partition_point(|&start| start <= clamped) - 1;
        let line_start = self.line_starts[line_idx];
        let col_utf8 = clamped.saturating_sub(line_start);
        let line = line_idx as u32;

        let col_utf16 = match self.wide_lines.binary_search_by_key(&line, |&(l, _)| l) {
            Err(_) => col_utf8,
            Ok(wide_idx) => {
                let mut utf16 = col_utf8;
                for wc in &self.wide_lines[wide_idx].1 {
                    if wc.start >= col_utf8 {
                        break;
                    }
                    let char_end = wc.start.saturating_add(u32::from(wc.len_utf8));
                    if col_utf8 >= char_end {
                        let diff = u32::from(wc.len_utf8).saturating_sub(u32::from(wc.len_utf16));
                        utf16 = utf16.saturating_sub(diff);
                    } else {
                        // Offset lies inside a multi-byte UTF-8 sequence; clamp to char start.
                        let inside = col_utf8.saturating_sub(wc.start);
                        utf16 = utf16.saturating_sub(inside);
                        break;
                    }
                }
                utf16
            }
        };

        LineCol {
            line,
            col_utf8,
            col_utf16,
        }
    }

    /// Convenience wrapper accepting a [`BytePos`].
    #[must_use]
    pub fn line_col_pos(&self, pos: BytePos) -> LineCol {
        self.line_col(pos.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_span_roundtrip_and_invariants() {
        let s = DebugSpan::new(10, 42).expect("valid span");
        assert_eq!(s.len(), 32);
        assert!(!s.is_empty());
        assert!(s.contains(10));
        assert!(s.contains(41));
        assert!(!s.contains(42));

        let raw = s.to_le_bytes();
        assert_eq!(DebugSpan::from_le_bytes(raw), Some(s));

        // Inverted span must fail closed.
        assert!(DebugSpan::new(42, 10).is_none());
        let inverted = [42, 0, 0, 0, 10, 0, 0, 0];
        assert!(DebugSpan::from_le_bytes(inverted).is_none());

        let merged = s.merge(DebugSpan::new(4, 18).expect("valid span"));
        assert_eq!(merged, DebugSpan { start: 4, end: 42 });
    }

    #[test]
    fn span_constructors_and_merge() {
        let f1 = FileId(1);
        let f2 = FileId(2);
        let a = Span::new(f1, 5, 12).expect("valid span");
        let b = Span::new(f1, 10, 20).expect("valid span");
        let c = Span::new(f2, 0, 4).expect("valid span");

        assert_eq!(a.start_pos(), BytePos(5));
        assert_eq!(a.end_pos(), BytePos(12));
        assert_eq!(a.len(), 7);
        assert!(!a.is_empty());
        assert!(a.contains(5));
        assert!(!a.contains(12));
        assert!(Span::new(f1, 12, 5).is_none());

        assert_eq!(a.merge(b), Some(Span { file: f1, start: 5, end: 20 }));
        assert_eq!(a.merge(c), None);

        let dbg = a.to_debug_span();
        assert_eq!(dbg, DebugSpan { start: 5, end: 12 });
        assert_eq!(Span::from_debug_span(f1, dbg), a);
        assert_eq!(Span::from(dbg), Span { file: FileId::DUMMY, start: 5, end: 12 });
    }

    #[test]
    fn line_index_empty_file() {
        let idx = LineIndex::new("");
        assert!(idx.is_empty());
        assert_eq!(idx.len(), 0);
        assert_eq!(idx.line_count(), 1);
        assert_eq!(idx.line_start(0), Some(0));
        assert_eq!(idx.line_start(1), None);

        let lc0 = idx.line_col(0);
        assert_eq!(
            lc0,
            LineCol {
                line: 0,
                col_utf8: 0,
                col_utf16: 0,
            }
        );
        // Out-of-bounds offset clamps cleanly to (0, 0, 0).
        assert_eq!(idx.line_col(99), lc0);
    }

    #[test]
    fn line_index_ascii_multiline() {
        let src = "let x = 1\nlet y = 2\n";
        let idx = LineIndex::new(src);
        assert_eq!(idx.line_count(), 3);
        assert_eq!(idx.line_start(0), Some(0));
        assert_eq!(idx.line_start(1), Some(10));
        assert_eq!(idx.line_start(2), Some(20));

        assert_eq!(
            idx.line_col(0),
            LineCol {
                line: 0,
                col_utf8: 0,
                col_utf16: 0,
            }
        );
        assert_eq!(
            idx.line_col(4),
            LineCol {
                line: 0,
                col_utf8: 4,
                col_utf16: 4,
            }
        );
        // '\n' at end of line 0
        assert_eq!(
            idx.line_col(9),
            LineCol {
                line: 0,
                col_utf8: 9,
                col_utf16: 9,
            }
        );
        // First byte of line 1
        assert_eq!(
            idx.line_col(10),
            LineCol {
                line: 1,
                col_utf8: 0,
                col_utf16: 0,
            }
        );
        // '2' on line 1
        assert_eq!(
            idx.line_col_pos(BytePos(18)),
            LineCol {
                line: 1,
                col_utf8: 8,
                col_utf16: 8,
            }
        );
        // EOF after trailing newline
        assert_eq!(
            idx.line_col(20),
            LineCol {
                line: 2,
                col_utf8: 0,
                col_utf16: 0,
            }
        );
        // Clamped past EOF
        assert_eq!(idx.line_col(500), idx.line_col(20));
    }

    #[test]
    fn line_index_multibyte_cjk_and_emoji_surrogate_pairs() {
        // Line 0: "a" (1B/1u16) + "中" (3B/1u16) + "😀" (4B/2u16) + "b" (1B/1u16) + "\n" (1B) = 10B
        // Line 1: "é" (2B/1u16) + "🦀" (4B/2u16) + "文" (3B/1u16) + "!" (1B/1u16) = 10B
        let src = "a中😀b\né🦀文!";
        let idx = LineIndex::with_uri(src, "unicode.gift");
        assert_eq!(idx.uri(), Some("unicode.gift"));
        assert_eq!(idx.line_count(), 2);
        assert_eq!(idx.line_start(0), Some(0));
        assert_eq!(idx.line_start(1), Some(10));

        // Line 0 offsets:
        // 0: 'a' -> utf8=0, utf16=0
        assert_eq!(
            idx.line_col(0),
            LineCol { line: 0, col_utf8: 0, col_utf16: 0 }
        );
        // 1: '中' -> utf8=1, utf16=1
        assert_eq!(
            idx.line_col(1),
            LineCol { line: 0, col_utf8: 1, col_utf16: 1 }
        );
        // 4: '😀' -> utf8=4, utf16=2 ('a' + '中')
        assert_eq!(
            idx.line_col(4),
            LineCol { line: 0, col_utf8: 4, col_utf16: 2 }
        );
        // 8: 'b' -> utf8=8, utf16=4 ('a' + '中' + surrogate pair for '😀')
        assert_eq!(
            idx.line_col(8),
            LineCol { line: 0, col_utf8: 8, col_utf16: 4 }
        );
        // 9: '\n' -> utf8=9, utf16=5
        assert_eq!(
            idx.line_col(9),
            LineCol { line: 0, col_utf8: 9, col_utf16: 5 }
        );

        // Line 1 offsets (line_start = 10):
        // 10: 'é' -> utf8=0, utf16=0
        assert_eq!(
            idx.line_col(10),
            LineCol { line: 1, col_utf8: 0, col_utf16: 0 }
        );
        // 12: '🦀' -> utf8=2, utf16=1 ('é')
        assert_eq!(
            idx.line_col(12),
            LineCol { line: 1, col_utf8: 2, col_utf16: 1 }
        );
        // 16: '文' -> utf8=6, utf16=3 ('é' + surrogate pair for '🦀')
        assert_eq!(
            idx.line_col(16),
            LineCol { line: 1, col_utf8: 6, col_utf16: 3 }
        );
        // 19: '!' -> utf8=9, utf16=4 ('é' + '🦀' + '文')
        assert_eq!(
            idx.line_col(19),
            LineCol { line: 1, col_utf8: 9, col_utf16: 4 }
        );
        // 20: EOF -> utf8=10, utf16=5
        assert_eq!(
            idx.line_col(20),
            LineCol { line: 1, col_utf8: 10, col_utf16: 5 }
        );

        // Mid-character byte offset inside '😀' (byte 6) clamps UTF-16 to start of '😀' (col 2).
        assert_eq!(
            idx.line_col(6),
            LineCol { line: 0, col_utf8: 6, col_utf16: 2 }
        );
    }
}
