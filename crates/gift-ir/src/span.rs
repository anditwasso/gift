//! Compact 8-byte `GFTSPAN1` source spans (`DebugSpan`), file-qualified [`Span`],
//! and O(log N) UTF-8/UTF-16 [`LineIndex`] mapping.

use core::mem::{align_of, offset_of, size_of};

/// Magic bytes for `GFTSPAN1` source-map tables.
pub const GFTSPAN1_MAGIC: [u8; 8] = *b"GFTSPAN1";

/// Compact 32-bit identifier for a source file in a compilation unit.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct FileId(pub u32);

impl FileId {
    pub const DUMMY: Self = Self(0);
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Zero-based UTF-8 byte offset within a source file.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct BytePos(pub u32);

impl BytePos {
    pub const ZERO: Self = Self(0);
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// File-qualified half-open UTF-8 byte span `[start, end)`.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub const DUMMY: Self = Self {
        file: FileId::DUMMY,
        start: 0,
        end: 0,
    };

    #[must_use]
    pub const fn new(file: FileId, start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { file, start, end })
        } else {
            None
        }
    }

    #[must_use]
    pub const fn from_debug_span(file: FileId, span: DebugSpan) -> Self {
        Self {
            file,
            start: span.start,
            end: span.end,
        }
    }
    #[must_use]
    pub const fn to_debug_span(self) -> DebugSpan {
        DebugSpan {
            start: self.start,
            end: self.end,
        }
    }
    #[must_use]
    pub const fn start_pos(self) -> BytePos {
        BytePos(self.start)
    }
    #[must_use]
    pub const fn end_pos(self) -> BytePos {
        BytePos(self.end)
    }
    #[must_use]
    pub const fn len(self) -> u32 {
        self.to_debug_span().len()
    }
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.to_debug_span().is_empty()
    }
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        self.to_debug_span().contains(byte_offset)
    }

    #[must_use]
    pub const fn merge(self, other: Self) -> Option<Self> {
        if self.file.0 == other.file.0 {
            Some(Self::from_debug_span(
                self.file,
                self.to_debug_span().merge(other.to_debug_span()),
            ))
        } else {
            None
        }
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
    pub start: u32,
    pub end: u32,
}

impl DebugSpan {
    pub const DUMMY: Self = Self { start: 0, end: 0 };

    #[must_use]
    pub const fn new(start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { start, end })
        } else {
            None
        }
    }
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        byte_offset >= self.start && byte_offset < self.end
    }

    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        Self {
            start: if self.start < other.start {
                self.start
            } else {
                other.start
            },
            end: if self.end > other.end {
                self.end
            } else {
                other.end
            },
        }
    }

    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 8] {
        let (s, e) = (self.start.to_le_bytes(), self.end.to_le_bytes());
        [s[0], s[1], s[2], s[3], e[0], e[1], e[2], e[3]]
    }

    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 8]) -> Option<Self> {
        Self::new(
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        )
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
    pub line: u32,
    pub col_utf8: u32,
    pub col_utf16: u32,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct WideChar {
    start: u32,
    len_utf8: u8,
    len_utf16: u8,
}

/// Precomputed line-start table supporting O(log N) binary search from byte offset
/// to 0-based [`LineCol`] (both UTF-8 byte column and UTF-16 code unit column).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LineIndex {
    len: u32,
    line_starts: Vec<u32>,
    wide_lines: Vec<(u32, Vec<WideChar>)>,
    uri: Option<String>,
}

impl LineIndex {
    #[must_use]
    pub fn new(src: &str) -> Self {
        Self::build(src, None)
    }
    #[must_use]
    pub fn with_uri(src: &str, uri: impl Into<String>) -> Self {
        Self::build(src, Some(uri.into()))
    }
    #[must_use]
    pub fn uri(&self) -> Option<&str> {
        self.uri.as_deref()
    }
    #[must_use]
    pub const fn len(&self) -> u32 {
        self.len
    }
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }
    #[must_use]
    pub fn line_start(&self, line: u32) -> Option<u32> {
        self.line_starts.get(line as usize).copied()
    }
    #[must_use]
    pub fn line_col_pos(&self, pos: BytePos) -> LineCol {
        self.line_col(pos.0)
    }

    fn build(src: &str, uri: Option<String>) -> Self {
        let len = u32::try_from(src.len()).unwrap_or(u32::MAX);
        let (mut line_starts, mut wide_lines) = (vec![0u32], Vec::new());
        let (mut line, mut line_start, mut wide) = (0u32, 0usize, Vec::new());

        for (byte_idx, ch) in src.char_indices() {
            if byte_idx >= u32::MAX as usize {
                break;
            }
            if ch == '\n' {
                if !wide.is_empty() {
                    wide_lines.push((line, core::mem::take(&mut wide)));
                }
                if let Ok(next_u32) = u32::try_from(byte_idx + 1) {
                    line_starts.push(next_u32);
                    line = line.saturating_add(1);
                    line_start = byte_idx + 1;
                }
            } else if !ch.is_ascii() {
                wide.push(WideChar {
                    start: u32::try_from(byte_idx.saturating_sub(line_start)).unwrap_or(u32::MAX),
                    len_utf8: ch.len_utf8() as u8,
                    len_utf16: ch.len_utf16() as u8,
                });
            }
        }
        if !wide.is_empty() {
            wide_lines.push((line, wide));
        }
        Self {
            len,
            line_starts,
            wide_lines,
            uri,
        }
    }

    /// Maps a UTF-8 byte offset to a 0-based [`LineCol`], clamping past EOF.
    #[must_use]
    pub fn line_col(&self, byte_offset: u32) -> LineCol {
        let clamped = byte_offset.min(self.len);
        let line_idx = self.line_starts.partition_point(|&start| start <= clamped) - 1;
        let col_utf8 = clamped.saturating_sub(self.line_starts[line_idx]);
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
                        utf16 = utf16.saturating_sub(
                            u32::from(wc.len_utf8).saturating_sub(u32::from(wc.len_utf16)),
                        );
                    } else {
                        utf16 = utf16.saturating_sub(col_utf8.saturating_sub(wc.start));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lc(line: u32, col_utf8: u32, col_utf16: u32) -> LineCol {
        LineCol {
            line,
            col_utf8,
            col_utf16,
        }
    }

    #[test]
    fn debug_span_roundtrip_and_invariants() {
        let s = DebugSpan::new(10, 42).expect("valid span");
        assert_eq!((s.len(), s.is_empty()), (32, false));
        assert!(s.contains(10) && s.contains(41) && !s.contains(42));
        assert_eq!(DebugSpan::from_le_bytes(s.to_le_bytes()), Some(s));
        assert!(
            DebugSpan::new(42, 10).is_none()
                && DebugSpan::from_le_bytes([42, 0, 0, 0, 10, 0, 0, 0]).is_none()
        );
        assert_eq!(
            s.merge(DebugSpan::new(4, 18).expect("valid span")),
            DebugSpan { start: 4, end: 42 }
        );
    }

    #[test]
    fn span_constructors_and_merge() {
        let (f1, f2) = (FileId(1), FileId(2));
        let (a, b, c) = (
            Span::new(f1, 5, 12).expect("a"),
            Span::new(f1, 10, 20).expect("b"),
            Span::new(f2, 0, 4).expect("c"),
        );
        assert_eq!(
            (a.start_pos(), a.end_pos(), a.len(), a.is_empty()),
            (BytePos(5), BytePos(12), 7, false)
        );
        assert!(a.contains(5) && !a.contains(12) && Span::new(f1, 12, 5).is_none());
        assert_eq!(
            (a.merge(b), a.merge(c)),
            (
                Some(Span {
                    file: f1,
                    start: 5,
                    end: 20
                }),
                None
            )
        );
        let dbg = a.to_debug_span();
        assert_eq!(dbg, DebugSpan { start: 5, end: 12 });
        assert_eq!(
            (Span::from_debug_span(f1, dbg), Span::from(dbg)),
            (
                a,
                Span {
                    file: FileId::DUMMY,
                    start: 5,
                    end: 12
                }
            )
        );
    }

    #[test]
    fn line_index_empty_file() {
        let idx = LineIndex::new("");
        assert_eq!((idx.is_empty(), idx.len(), idx.line_count()), (true, 0, 1));
        assert_eq!((idx.line_start(0), idx.line_start(1)), (Some(0), None));
        assert_eq!(
            (idx.line_col(0), idx.line_col(99)),
            (lc(0, 0, 0), lc(0, 0, 0))
        );
    }

    #[test]
    fn line_index_ascii_multiline() {
        let idx = LineIndex::new("let x = 1\nlet y = 2\n");
        assert_eq!(
            (
                idx.line_count(),
                idx.line_start(0),
                idx.line_start(1),
                idx.line_start(2)
            ),
            (3, Some(0), Some(10), Some(20))
        );
        for (off, line, col) in [
            (0, 0, 0),
            (4, 0, 4),
            (9, 0, 9),
            (10, 1, 0),
            (20, 2, 0),
            (500, 2, 0),
        ] {
            assert_eq!(idx.line_col(off), lc(line, col, col));
        }
        assert_eq!(idx.line_col_pos(BytePos(18)), lc(1, 8, 8));
    }

    #[test]
    fn line_index_multibyte_cjk_and_emoji_surrogate_pairs() {
        let idx = LineIndex::with_uri("a中😀b\né🦀文!", "unicode.gift");
        assert_eq!(
            (
                idx.uri(),
                idx.line_count(),
                idx.line_start(0),
                idx.line_start(1)
            ),
            (Some("unicode.gift"), 2, Some(0), Some(10))
        );
        for (off, line, u8_col, u16_col) in [
            (0, 0, 0, 0),
            (1, 0, 1, 1),
            (4, 0, 4, 2),
            (6, 0, 6, 2),
            (8, 0, 8, 4),
            (9, 0, 9, 5),
            (10, 1, 0, 0),
            (12, 1, 2, 1),
            (16, 1, 6, 3),
            (19, 1, 9, 4),
            (20, 1, 10, 5),
        ] {
            assert_eq!(idx.line_col(off), lc(line, u8_col, u16_col));
        }
    }
}
