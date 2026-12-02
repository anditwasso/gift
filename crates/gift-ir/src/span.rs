// SPDX-License-Identifier: MPL-2.0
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
    /// Returns the raw `u32` identifier or byte offset.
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
    /// Returns the raw `u32` identifier or byte offset.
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

    /// Constructs a [`Span`] if `start <= end`, returning `None` otherwise.
    #[must_use]
    pub const fn new(file: FileId, start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { file, start, end })
        } else {
            None
        }
    }

    /// Attaches `file` to a compact [`DebugSpan`].
    #[must_use]
    pub const fn from_debug_span(file: FileId, span: DebugSpan) -> Self {
        Self {
            file,
            start: span.start,
            end: span.end,
        }
    }
    /// Strips the [`FileId`] and returns a compact [`DebugSpan`].
    #[must_use]
    pub const fn to_debug_span(self) -> DebugSpan {
        DebugSpan {
            start: self.start,
            end: self.end,
        }
    }
    /// Returns the inclusive start byte offset.
    #[must_use]
    pub const fn start_pos(self) -> BytePos {
        BytePos(self.start)
    }
    /// Returns the exclusive end byte offset.
    #[must_use]
    pub const fn end_pos(self) -> BytePos {
        BytePos(self.end)
    }
    /// Returns the byte length of this span.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.to_debug_span().len()
    }
    /// Returns `true` if `start >= end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.to_debug_span().is_empty()
    }
    /// Returns `true` if `byte_offset` lies within `[start, end)`.
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        self.to_debug_span().contains(byte_offset)
    }

    /// Returns the smallest covering [`Span`] if both share the same [`FileId`].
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

    /// Constructs a [`DebugSpan`] if `start <= end`, returning `None` otherwise.
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { start, end })
        } else {
            None
        }
    }
    /// Returns the byte length of this span.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }
    /// Returns `true` if `start >= end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
    /// Returns `true` if `byte_offset` lies within `[start, end)`.
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        byte_offset >= self.start && byte_offset < self.end
    }

    /// Returns the smallest [`DebugSpan`] covering both `self` and `other`.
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

    /// Encodes this [`DebugSpan`] as 8 little-endian bytes.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 8] {
        let (s, e) = (self.start.to_le_bytes(), self.end.to_le_bytes());
        [s[0], s[1], s[2], s[3], e[0], e[1], e[2], e[3]]
    }

    /// Decodes a [`DebugSpan`] from 8 little-endian bytes if `start <= end`.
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
    /// Builds a [`LineIndex`] for source text `src` without a URI.
    #[must_use]
    pub fn new(src: &str) -> Self {
        Self::build(src, None)
    }
    /// Builds a [`LineIndex`] for source text `src` associated with `uri`.
    #[must_use]
    pub fn with_uri(src: &str, uri: impl Into<String>) -> Self {
        Self::build(src, Some(uri.into()))
    }
    /// Returns the associated document URI, if any.
    #[must_use]
    pub fn uri(&self) -> Option<&str> {
        self.uri.as_deref()
    }
    /// Returns the indexed source length in bytes.
    #[must_use]
    pub const fn len(&self) -> u32 {
        self.len
    }
    /// Returns `true` if the indexed source is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Returns the total number of lines in the indexed source.
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }
    /// Returns the starting byte offset of 0-based `line`, if in bounds.
    #[must_use]
    pub fn line_start(&self, line: u32) -> Option<u32> {
        self.line_starts.get(line as usize).copied()
    }
    /// Maps a [`BytePos`] to a 0-based [`LineCol`], clamping past EOF.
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
#[path = "span_tests.rs"]
mod tests;
